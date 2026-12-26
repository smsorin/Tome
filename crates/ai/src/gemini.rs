//! Google Gemini, over its REST API (Google has no Rust SDK for it).

use std::time::Duration;

use async_trait::async_trait;
use reqwest::header::{HeaderMap, HeaderValue, RETRY_AFTER};
use serde::Deserialize;
use serde::de::DeserializeOwned;
use serde_json::{Value, json};

use crate::{Answer, Assistant, Embedder, Error, Purpose, Question, Result, Usage};

const BASE_URL: &str = "https://generativelanguage.googleapis.com";
pub(crate) const DEFAULT_MODEL: &str = "gemini-helium";
pub(crate) const DEFAULT_QUICK_MODEL: &str = "gemini-3.5-flash-lite";
/// Limit for thinking plus answer.
const MAX_TOKENS: u32 = 16_000;

pub(crate) const DEFAULT_EMBEDDING_MODEL: &str = "gemini-embedding-2";
/// The model's full 3072 dimensions are hardly better in Google's benchmarks,
/// for four times the storage.
const DIMENSIONS: usize = 768;
/// The most texts sent in one request.
const EMBED_BATCH: usize = 100;

/// An authenticated connection to the Gemini API.
struct Api {
    http: reqwest::Client,
    base_url: String,
}

impl Api {
    fn new(api_key: &str) -> Result<Self> {
        let config = |e: &dyn std::fmt::Display| Error::Config(e.to_string());
        let mut key = HeaderValue::from_str(api_key).map_err(|e| config(&e))?;
        key.set_sensitive(true);
        let http = reqwest::Client::builder()
            .default_headers(HeaderMap::from_iter([(
                "x-goog-api-key".parse().expect("valid header name"),
                key,
            )]))
            // A redirect would pass the key and the notes on to another host.
            .redirect(reqwest::redirect::Policy::none())
            .connect_timeout(Duration::from_secs(10))
            .timeout(Duration::from_secs(600))
            .build()
            .map_err(|e| config(&e))?;
        Ok(Self {
            http,
            base_url: BASE_URL.to_owned(),
        })
    }

    async fn post<T: DeserializeOwned>(&self, path: &str, body: &Value) -> Result<T> {
        let url = format!("{}/v1beta/{path}", self.base_url);
        let response = self.http.post(url).json(body).send().await?;
        let status = response.status();
        if status.is_success() {
            return Ok(response.json().await?);
        }
        let retry_after = response
            .headers()
            .get(RETRY_AFTER)
            .and_then(|v| v.to_str().ok()?.parse().ok())
            .map(Duration::from_secs);
        let body: Value = response.json().await.unwrap_or_default();
        let message = body["error"]["message"]
            .as_str()
            .map_or_else(|| status.to_string(), str::to_owned);
        Err(Error::from_status(status.as_u16(), message, retry_after))
    }
}

impl From<reqwest::Error> for Error {
    fn from(error: reqwest::Error) -> Self {
        if error.is_decode() {
            Self::Api(error.to_string())
        } else {
            Self::Unavailable(error.to_string())
        }
    }
}

pub struct Gemini {
    api: Api,
    model: String,
}

impl Gemini {
    pub fn new(api_key: &str, model: Option<&str>) -> Result<Self> {
        Ok(Self {
            api: Api::new(api_key)?,
            model: model.unwrap_or(DEFAULT_MODEL).to_owned(),
        })
    }
}

/// The parts we use of an `Interaction`.
#[derive(Deserialize)]
struct Interaction {
    status: String,
    model: Option<String>,
    #[serde(default)]
    steps: Vec<Step>,
    #[serde(default)]
    usage: InteractionUsage,
    #[serde(default)]
    errors: Vec<InteractionError>,
}

#[derive(Deserialize)]
struct Step {
    #[serde(rename = "type")]
    kind: String,
    #[serde(default)]
    content: Vec<Content>,
}

#[derive(Deserialize)]
struct Content {
    /// Only text content has it.
    #[serde(default)]
    text: String,
}

#[derive(Default, Deserialize)]
#[serde(default)]
struct InteractionUsage {
    total_input_tokens: u64,
    total_cached_tokens: u64,
    total_output_tokens: u64,
    total_thought_tokens: u64,
}

#[derive(Deserialize)]
struct InteractionError {
    #[serde(default)]
    message: String,
}

#[async_trait]
impl Assistant for Gemini {
    async fn ask(&self, question: &Question) -> Result<Answer> {
        // Gemini caches the beginning of its input by itself.
        let mut input = question.context.join("\n\n");
        if !input.is_empty() {
            input.push_str("\n\n");
        }
        input.push_str(&question.text);
        let mut body = json!({
            "model": self.model,
            "input": input,
            // By default Google keeps every request and answer for weeks.
            "store": false,
            "generation_config": {
                "max_output_tokens": MAX_TOKENS,
                "thinking_level": if question.quick { "low" } else { "medium" },
            },
        });
        if let Some(instructions) = &question.instructions {
            body["system_instruction"] = json!(instructions);
        }

        let reply: Interaction = self.api.post("interactions", &body).await?;
        let text: String = reply
            .steps
            .iter()
            .filter(|step| step.kind == "model_output")
            .flat_map(|step| &step.content)
            .map(|content| content.text.as_str())
            .collect();
        let truncated = match reply.status.as_str() {
            "completed" => false,
            "incomplete" => true,
            status => return Err(no_answer(status, &reply.errors)),
        };
        if text.is_empty() {
            return Err(no_answer(&reply.status, &reply.errors));
        }
        Ok(Answer {
            text,
            truncated,
            model: reply.model.unwrap_or_else(|| self.model.clone()),
            usage: Usage {
                input_tokens: reply.usage.total_input_tokens,
                cached_tokens: reply.usage.total_cached_tokens,
                output_tokens: reply.usage.total_output_tokens + reply.usage.total_thought_tokens,
            },
        })
    }
}

fn no_answer(status: &str, errors: &[InteractionError]) -> Error {
    let details: Vec<_> = errors.iter().map(|e| e.message.as_str()).collect();
    Error::NoAnswer(
        format!("status {status} {}", details.join("; "))
            .trim()
            .into(),
    )
}

pub struct GeminiEmbedder {
    api: Api,
    model: String,
}

impl GeminiEmbedder {
    pub fn new(api_key: &str, model: Option<&str>) -> Result<Self> {
        let model = model.unwrap_or(DEFAULT_EMBEDDING_MODEL);
        if model == "gemini-embedding-001" {
            // It's told the purpose differently, and doesn't normalize.
            return Err(Error::Config(format!("{model} is too old")));
        }
        Ok(Self {
            api: Api::new(api_key)?,
            model: model.to_owned(),
        })
    }
}

#[derive(Deserialize)]
struct Embeddings {
    embeddings: Vec<Embedding>,
}

#[derive(Deserialize)]
struct Embedding {
    values: Vec<f32>,
}

#[async_trait]
impl Embedder for GeminiEmbedder {
    fn model(&self) -> &str {
        &self.model
    }

    fn dimensions(&self) -> usize {
        DIMENSIONS
    }

    async fn embed(&self, texts: &[String], purpose: Purpose) -> Result<Vec<Vec<f32>>> {
        let mut vectors = Vec::with_capacity(texts.len());
        for batch in texts.chunks(EMBED_BATCH) {
            let requests: Vec<_> = batch
                .iter()
                .map(|text| {
                    json!({
                        "model": format!("models/{}", self.model),
                        "content": {"parts": [{"text": with_purpose(text, purpose)}]},
                        "output_dimensionality": DIMENSIONS,
                    })
                })
                .collect();
            let path = format!("models/{}:batchEmbedContents", self.model);
            let reply: Embeddings = self
                .api
                .post(&path, &json!({ "requests": requests }))
                .await?;
            // Never pair a text with another one's vector.
            if reply.embeddings.len() != batch.len()
                || reply
                    .embeddings
                    .iter()
                    .any(|e| e.values.len() != DIMENSIONS)
            {
                return Err(Error::Api("unexpected number or size of vectors".into()));
            }
            // Already normalized by this model, also when shortened.
            vectors.extend(reply.embeddings.into_iter().map(|e| e.values));
        }
        Ok(vectors)
    }
}

/// This model takes the purpose as a prefix of the text, in Google's wording.
fn with_purpose(text: &str, purpose: Purpose) -> String {
    match purpose {
        Purpose::Document => format!("title: none | text: {text}"),
        Purpose::Query => format!("task: search result | query: {text}"),
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::testing::FakeApi;

    fn gemini(api: &FakeApi, model: Option<&str>) -> Gemini {
        let mut gemini = Gemini::new("secret", model).unwrap();
        gemini.api.base_url = api.url.clone();
        gemini
    }

    fn embedder(api: &FakeApi) -> GeminiEmbedder {
        let mut embedder = GeminiEmbedder::new("secret", None).unwrap();
        embedder.api.base_url = api.url.clone();
        embedder
    }

    fn question() -> Question {
        Question {
            instructions: Some("Be brief.".into()),
            context: vec![],
            text: "What's next?".into(),
            quick: false,
        }
    }

    fn interaction(status: &str) -> Value {
        json!({
            "id": "v1_1", "object": "interaction", "status": status,
            "model": "gemini-helium",
            "steps": [
                {"type": "thought", "signature": "s", "summary": [{"type": "text", "text": "hmm"}]},
                {"type": "model_output", "content": [
                    {"type": "text", "text": "Buy "},
                    {"type": "image", "data": ""},
                    {"type": "text", "text": "milk."}
                ]}
            ],
            "usage": {"total_input_tokens": 12, "total_cached_tokens": 5, "total_output_tokens": 30, "total_thought_tokens": 4}
        })
    }

    #[tokio::test]
    async fn asks_and_answers() {
        let api = FakeApi::start(200, interaction("completed")).await;
        let answer = gemini(&api, None).ask(&question()).await.unwrap();
        assert_eq!(
            answer,
            Answer {
                text: "Buy milk.".into(),
                truncated: false,
                model: "gemini-helium".into(),
                usage: Usage {
                    input_tokens: 12,
                    cached_tokens: 5,
                    output_tokens: 34
                },
            }
        );

        let request = api.request();
        assert_eq!(request.path, "/v1beta/interactions");
        assert_eq!(request.headers["x-goog-api-key"], "secret");
        assert_eq!(
            request.body,
            json!({
                "model": "gemini-helium",
                "input": "What's next?",
                "system_instruction": "Be brief.",
                "store": false,
                "generation_config": {"max_output_tokens": 16000, "thinking_level": "medium"},
            })
        );
    }

    #[tokio::test]
    async fn model_can_be_chosen_and_instructions_left_out() {
        let mut reply = interaction("incomplete");
        reply["model"] = Value::Null;
        let api = FakeApi::start(200, reply).await;
        let question = Question {
            instructions: None,
            context: vec!["note 1".into(), "note 2".into()],
            quick: true,
            ..question()
        };
        let gemini = gemini(&api, Some("gemini-4-carbon"));
        let answer = gemini.ask(&question).await.unwrap();
        assert!(answer.truncated);
        assert_eq!(answer.model, "gemini-4-carbon");
        let body = api.request().body;
        assert_eq!(body["model"], "gemini-4-carbon");
        assert_eq!(body["generation_config"]["thinking_level"], "low");
        assert_eq!(body["input"], "note 1\n\nnote 2\n\nWhat's next?");
        assert_eq!(body.get("system_instruction"), None);
    }

    #[tokio::test]
    async fn failures_and_empty_answers_are_errors() {
        let mut failed = interaction("failed");
        failed["errors"] = json!([{"code": "x", "message": "blocked"}]);
        let empty = json!({"status": "completed"});
        for (reply, message) in [
            (failed, "status failed blocked"),
            (empty, "status completed"),
        ] {
            let api = FakeApi::start(200, reply).await;
            let err = gemini(&api, None).ask(&question()).await.unwrap_err();
            assert!(
                matches!(&err, Error::NoAnswer(m) if m == message),
                "{err:?}"
            );
        }
    }

    #[tokio::test]
    async fn api_errors_are_translated() {
        let ask = async |status, body: Value| {
            let api = FakeApi::start(status, body).await;
            gemini(&api, None).ask(&question()).await.unwrap_err()
        };
        let body = json!({"error": {"code": 0, "message": "details"}});
        assert!(matches!(ask(403, body.clone()).await, Error::Auth(m) if m == "details"));
        assert!(matches!(ask(400, body.clone()).await, Error::Api(m) if m == "details"));
        assert!(matches!(ask(503, json!("?")).await, Error::Unavailable(m) if m.contains("503")));
        assert!(matches!(
            ask(429, body).await,
            Error::RateLimited { message, retry_after: Some(t) }
                if message == "details" && t == Duration::from_secs(7)
        ));
        // Not followed: it would send the key and the notes elsewhere.
        assert!(matches!(ask(307, json!({})).await, Error::Api(_)));
    }

    #[tokio::test]
    async fn unreachable_and_unreadable() {
        let mut api = FakeApi::start(200, json!("not an interaction")).await;
        let err = gemini(&api, None).ask(&question()).await.unwrap_err();
        assert!(matches!(err, Error::Api(_)), "{err:?}");

        api.url = "http://127.0.0.1:1".into();
        let err = gemini(&api, None).ask(&question()).await.unwrap_err();
        assert!(matches!(err, Error::Unavailable(_)), "{err:?}");
    }

    fn vectors(first: usize, count: usize) -> Value {
        let embedding = |i| json!({"values": vec![i as f32; DIMENSIONS]});
        json!({"embeddings": (first..first + count).map(embedding).collect::<Vec<_>>()})
    }

    #[tokio::test]
    async fn embeds_in_order_across_batches() {
        let api = FakeApi::start_with(vec![(200, vectors(0, 100)), (200, vectors(100, 1))]).await;
        let texts: Vec<_> = (0..101).map(|i| format!("note {i}")).collect();
        let embedder = embedder(&api);
        let result = embedder.embed(&texts, Purpose::Document).await.unwrap();
        assert_eq!(result.len(), 101);
        for (i, vector) in result.iter().enumerate() {
            assert_eq!(vector.len(), embedder.dimensions());
            assert_eq!(vector[0], i as f32);
        }

        let request = api.request();
        assert_eq!(
            request.path,
            format!("/v1beta/models/{}:batchEmbedContents", embedder.model())
        );
        assert_eq!(request.body["requests"].as_array().unwrap().len(), 100);
        assert_eq!(
            api.request().body["requests"],
            json!([{
                "model": "models/gemini-embedding-2",
                "content": {"parts": [{"text": "title: none | text: note 100"}]},
                "output_dimensionality": 768,
            }])
        );
    }

    #[tokio::test]
    async fn queries_are_marked_as_such() {
        let api = FakeApi::start(200, vectors(0, 1)).await;
        let texts = ["milk".to_owned()];
        embedder(&api).embed(&texts, Purpose::Query).await.unwrap();
        assert_eq!(
            api.request().body["requests"][0]["content"]["parts"][0]["text"],
            "task: search result | query: milk"
        );
    }

    #[tokio::test]
    async fn embedding_model_can_be_chosen() {
        let api = FakeApi::start(200, vectors(0, 1)).await;
        let mut embedder = GeminiEmbedder::new("secret", Some("gemini-embedding-3")).unwrap();
        embedder.api.base_url = api.url.clone();
        let texts = ["milk".to_owned()];
        embedder.embed(&texts, Purpose::Query).await.unwrap();
        let request = api.request();
        assert!(
            request
                .path
                .ends_with("/gemini-embedding-3:batchEmbedContents")
        );
        let model = &request.body["requests"][0]["model"];
        assert_eq!(model, "models/gemini-embedding-3");

        let old = GeminiEmbedder::new("secret", Some("gemini-embedding-001"));
        assert!(matches!(old, Err(Error::Config(_))));
    }

    #[tokio::test]
    async fn nothing_to_embed_sends_nothing() {
        let api = FakeApi::start_with(vec![]).await;
        let result = embedder(&api).embed(&[], Purpose::Document).await.unwrap();
        assert!(result.is_empty());
    }

    #[tokio::test]
    async fn missing_or_misshapen_vectors_are_errors() {
        let short = json!({"embeddings": [{"values": [1.0]}]});
        for reply in [vectors(0, 0), short] {
            let api = FakeApi::start(200, reply).await;
            let texts = ["milk".to_owned()];
            let result = embedder(&api).embed(&texts, Purpose::Query).await;
            assert!(matches!(result, Err(Error::Api(_))), "{result:?}");
        }
    }
}
