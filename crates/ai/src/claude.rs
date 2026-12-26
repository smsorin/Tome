//! Anthropic Claude, through the official SDK.

use anthropic::types::beta::messages::{
    BetaCacheControl, BetaContentBlockParam, BetaEffortLevel, BetaFallbacksParam, BetaMessageParam,
    BetaOutputConfig, BetaStopReason, BetaTextBlockParam, MessageCreateParams,
};
use anthropic::{CallError, Client, ClientBuilder};
use async_trait::async_trait;

use crate::{Answer, Assistant, Error, Question, Result, Usage};

pub(crate) const DEFAULT_MODEL: &str = "claude-opus-5-6";
pub(crate) const DEFAULT_QUICK_MODEL: &str = "claude-haiku-5-5";
/// Limit for thinking plus answer; about the most that works unstreamed.
const MAX_TOKENS: i64 = 16_000;
/// Where Claude is told to cache the context, in parts from its end. It only
/// looks for what it has at these places and up to 19 parts before each. The
/// ones further back are for when some of the last parts have changed.
const CACHE_POINTS: [usize; 4] = [0, 4, 16, 64];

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
        let effort = if question.quick {
            BetaEffortLevel::Low
        } else {
            BetaEffortLevel::Medium
        };
        let mut params = MessageCreateParams::new(
            self.model.as_str(),
            [BetaMessageParam::user(content(question))],
            MAX_TOKENS,
        )
        .output_config(BetaOutputConfig::new().effort(effort))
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
        let tokens = |count: Option<i64>| count.unwrap_or(0) as u64;
        let cached_tokens = tokens(message.usage.cache_read_input_tokens);
        let newly_cached = tokens(message.usage.cache_creation_input_tokens);
        Ok(Answer {
            text,
            truncated: matches!(
                message.stop_reason,
                Some(BetaStopReason::MaxTokens | BetaStopReason::ModelContextWindowExceeded)
            ),
            model: message.model.to_string(),
            usage: Usage {
                // Anthropic counts only what comes after the last cache point.
                input_tokens: message.usage.input_tokens as u64 + cached_tokens + newly_cached,
                cached_tokens,
                output_tokens: message.usage.output_tokens as u64,
            },
        })
    }
}

/// The context and then the question, as one block each.
fn content(question: &Question) -> Vec<BetaContentBlockParam> {
    let parts = question.context.len();
    let context = question.context.iter().enumerate().map(|(i, part)| {
        let block = BetaTextBlockParam::new(part.as_str());
        if CACHE_POINTS.contains(&(parts - 1 - i)) {
            block.cache_control(BetaCacheControl::ephemeral())
        } else {
            block
        }
    });
    context
        .chain([BetaTextBlockParam::new(question.text.as_str())])
        .map(Into::into)
        .collect()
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
            "usage": {
                "input_tokens": 12, "output_tokens": 34,
                "cache_read_input_tokens": 500, "cache_creation_input_tokens": 100
            }
        })
    }

    fn question() -> Question {
        Question {
            instructions: Some("Be brief.".into()),
            context: vec![],
            text: "What's next?".into(),
            quick: false,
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
                    input_tokens: 612,
                    cached_tokens: 500,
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
    async fn context_comes_first_and_is_cached_at_a_few_places() {
        let reply = message(json!([{"type": "text", "text": "Hi"}]), "end_turn");
        let api = FakeApi::start(200, reply).await;
        let question = Question {
            context: (0..70).map(|i| format!("note {i}")).collect(),
            ..question()
        };
        claude(&api, None).ask(&question).await.unwrap();
        let body = api.request().body;
        let blocks = body["messages"][0]["content"].as_array().unwrap();
        let texts: Vec<_> = blocks.iter().map(|b| b["text"].as_str().unwrap()).collect();
        assert_eq!(texts.len(), 71);
        assert_eq!((texts[0], texts[69]), ("note 0", "note 69"));
        assert_eq!(texts[70], "What's next?");
        let cached: Vec<_> = blocks
            .iter()
            .filter(|b| b["cache_control"] == json!({"type": "ephemeral"}))
            .map(|b| b["text"].as_str().unwrap())
            .collect();
        assert_eq!(cached, ["note 5", "note 53", "note 65", "note 69"]);
    }

    #[tokio::test]
    async fn model_can_be_chosen_and_instructions_left_out() {
        let content = json!([{"type": "text", "text": "Hi"}]);
        let api = FakeApi::start(200, message(content, "max_tokens")).await;
        let question = Question {
            instructions: None,
            quick: true,
            ..question()
        };
        let claude = claude(&api, Some("claude-haiku-5-5"));
        assert!(claude.ask(&question).await.unwrap().truncated);
        let body = api.request().body;
        assert_eq!(body["model"], "claude-haiku-5-5");
        assert_eq!(body["output_config"]["effort"], "low");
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
