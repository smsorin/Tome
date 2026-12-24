//! Anthropic Claude, through the official SDK.

use anthropic::types::beta::messages::{
    BetaEffortLevel, BetaFallbacksParam, BetaMessageParam, BetaOutputConfig, BetaStopReason,
    MessageCreateParams,
};
use anthropic::{CallError, Client, ClientBuilder};
use async_trait::async_trait;

use crate::{Answer, Assistant, Error, Question, Result, Usage};

const DEFAULT_MODEL: &str = "claude-opus-5-6";
/// Limit for thinking plus answer; about the most that works unstreamed.
const MAX_TOKENS: i64 = 16_000;

pub struct Claude {
    client: Client,
    model: String,
}

impl Claude {
    pub fn new(api_key: &str, model: Option<&str>) -> Result<Self> {
        Self::build(Client::builder().api_key(api_key), model)
    }

    fn build(builder: ClientBuilder, model: Option<&str>) -> Result<Self> {
        Ok(Self {
            client: builder.build().map_err(|e| Error::Config(e.to_string()))?,
            model: model.unwrap_or(DEFAULT_MODEL).to_owned(),
        })
    }
}

#[async_trait]
impl Assistant for Claude {
    async fn ask(&self, question: &Question) -> Result<Answer> {
        let mut params = MessageCreateParams::new(
            self.model.as_str(),
            [BetaMessageParam::user(question.text.as_str())],
            MAX_TOKENS,
        )
        .output_config(BetaOutputConfig::new().effort(BetaEffortLevel::Medium))
        // If the model's safety filter declines a harmless question, Anthropic
        // retries it on another Claude model.
        .add_beta("server-side-fallback-2026-07-01")
        .fallbacks(BetaFallbacksParam::Default);
        if let Some(instructions) = &question.instructions {
            params = params.system(instructions.as_str());
        }

        let message = self.client.beta().messages().create(params).await?;
        if message.stop_reason == Some(BetaStopReason::Refusal) {
            return Err(Error::NoAnswer("Claude declined to answer".into()));
        }
        let text = message.text();
        if text.is_empty() {
            return Err(Error::NoAnswer(format!(
                "no text (stop reason: {:?})",
                message.stop_reason
            )));
        }
        Ok(Answer {
            text,
            truncated: matches!(
                message.stop_reason,
                Some(BetaStopReason::MaxTokens | BetaStopReason::ModelContextWindowExceeded)
            ),
            model: message.model.to_string(),
            usage: Usage {
                input_tokens: message.usage.input_tokens as u64,
                output_tokens: message.usage.output_tokens as u64,
            },
        })
    }
}

impl From<CallError> for Error {
    fn from(error: CallError) -> Self {
        match &error {
            CallError::Api(e) => Self::from_status(
                e.status().as_u16(),
                e.message().unwrap_or("no details").to_owned(),
                e.retry_after(),
            ),
            CallError::Timeout(_) | CallError::Connection(_) => {
                Self::Unavailable(error.to_string())
            }
            _ => Self::Api(error.to_string()),
        }
    }
}

#[cfg(test)]
mod tests {
    use std::time::Duration;

    use serde_json::{Value, json};

    use super::*;
    use crate::testing::FakeApi;

    fn claude(api: &FakeApi, model: Option<&str>) -> Claude {
        let builder = Client::builder()
            .api_key("secret")
            .base_url(&api.url)
            .max_retries(0);
        Claude::build(builder, model).unwrap()
    }

    fn message(content: Value, stop_reason: &str) -> Value {
        json!({
            "id": "msg_1", "type": "message", "role": "assistant",
            "model": "claude-opus-5-6", "content": content,
            "stop_reason": stop_reason, "stop_sequence": null,
            "usage": {"input_tokens": 12, "output_tokens": 34}
        })
    }

    fn question() -> Question {
        Question {
            instructions: Some("Be brief.".into()),
            text: "What's next?".into(),
        }
    }

    #[tokio::test]
    async fn asks_and_answers() {
        let content = json!([
            {"type": "thinking", "thinking": "hmm", "signature": "s"},
            {"type": "text", "text": "Buy "},
            {"type": "text", "text": "milk."}
        ]);
        let api = FakeApi::start(200, message(content, "end_turn")).await;
        let answer = claude(&api, None).ask(&question()).await.unwrap();
        assert_eq!(
            answer,
            Answer {
                text: "Buy milk.".into(),
                truncated: false,
                model: "claude-opus-5-6".into(),
                usage: Usage {
                    input_tokens: 12,
                    output_tokens: 34
                },
            }
        );

        let request = api.request();
        assert!(request.path.starts_with("/v1/messages"));
        assert_eq!(request.headers["authorization"], "Bearer secret");
        assert_eq!(
            request.headers["anthropic-beta"],
            "server-side-fallback-2026-07-01"
        );
        assert_eq!(request.body["model"], DEFAULT_MODEL);
        assert_eq!(request.body["system"], "Be brief.");
        assert_eq!(request.body["fallbacks"], "default");
        assert_eq!(request.body["output_config"]["effort"], "medium");
        assert_eq!(request.body["messages"][0]["role"], "user");
        assert!(
            request.body["messages"]
                .to_string()
                .contains("What's next?")
        );
    }

    #[tokio::test]
    async fn model_can_be_chosen_and_instructions_left_out() {
        let content = json!([{"type": "text", "text": "Hi"}]);
        let api = FakeApi::start(200, message(content, "max_tokens")).await;
        let question = Question {
            instructions: None,
            ..question()
        };
        let claude = claude(&api, Some("claude-haiku-5-5"));
        assert!(claude.ask(&question).await.unwrap().truncated);
        let body = api.request().body;
        assert_eq!(body["model"], "claude-haiku-5-5");
        assert_eq!(body.get("system"), None);
    }

    #[tokio::test]
    async fn refusals_and_empty_answers_are_errors() {
        // A refusal can come after part of an answer, which must not be used.
        let partial = json!([{"type": "text", "text": "Well,"}]);
        for (content, stop) in [(partial, "refusal"), (json!([]), "max_tokens")] {
            let api = FakeApi::start(200, message(content, stop)).await;
            let err = claude(&api, None).ask(&question()).await.unwrap_err();
            assert!(matches!(err, Error::NoAnswer(_)), "{stop}: {err:?}");
        }
    }

    #[tokio::test]
    async fn api_errors_are_translated() {
        let body = json!({"type": "error", "error": {"type": "some_error", "message": "details"}});
        let ask = async |status| {
            let api = FakeApi::start(status, body.clone()).await;
            claude(&api, None).ask(&question()).await.unwrap_err()
        };
        assert!(matches!(ask(401).await, Error::Auth(m) if m == "details"));
        assert!(matches!(ask(404).await, Error::Api(m) if m == "details"));
        assert!(matches!(ask(529).await, Error::Unavailable(m) if m == "details"));
        assert!(matches!(
            ask(429).await,
            Error::RateLimited { message, retry_after: Some(t) }
                if message == "details" && t == Duration::from_secs(7)
        ));
    }

    #[tokio::test]
    async fn unreachable_and_unreadable() {
        let mut api = FakeApi::start(200, json!("not a message")).await;
        let err = claude(&api, None).ask(&question()).await.unwrap_err();
        assert!(matches!(err, Error::Api(_)), "{err:?}");

        api.url = "http://127.0.0.1:1".into();
        let err = claude(&api, None).ask(&question()).await.unwrap_err();
        assert!(matches!(err, Error::Unavailable(_)), "{err:?}");
    }
}
