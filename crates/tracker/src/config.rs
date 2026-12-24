//! Settings of a notes directory: the TOML file `.tracker` in its root (D-040).
//!
//! The file is versioned with the notes, so it must not hold secrets: API
//! keys come from environment variables.

use std::path::Path;

use ai::{Assistant, Embedder, Provider};
use anyhow::Context;
use serde::de::Error;
use serde::{Deserialize, Deserializer};

pub const FILE: &str = ".tracker";

/// Everything is optional, but a misspelt setting is an error.
#[derive(Debug, Default, PartialEq, Deserialize)]
#[serde(default, deny_unknown_fields)]
pub struct Config {
    pub ai: AiConfig,
}

/// Without a section, that part of the AI integration is off.
#[derive(Debug, Default, PartialEq, Deserialize)]
#[serde(default, deny_unknown_fields)]
pub struct AiConfig {
    pub assistant: Option<ModelConfig>,
    pub embeddings: Option<EmbeddingsConfig>,
}

#[derive(Debug, PartialEq, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct ModelConfig {
    pub provider: Provider,
    /// The provider's default if left out.
    pub model: Option<String>,
}

#[derive(Debug, PartialEq, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct EmbeddingsConfig {
    pub provider: Provider,
    /// The provider's default if left out.
    pub model: Option<String>,
    /// Pages less similar than this (0 to 1) aren't suggested. Which value is
    /// right depends on the model.
    #[serde(default = "default_min_similarity", deserialize_with = "similarity")]
    pub min_similarity: f32,
}

fn default_min_similarity() -> f32 {
    crate::related::MIN_SIMILARITY
}

fn similarity<'de, D: Deserializer<'de>>(value: D) -> Result<f32, D::Error> {
    let value = f32::deserialize(value)?;
    if (0.0..=1.0).contains(&value) {
        Ok(value)
    } else {
        Err(D::Error::custom("min_similarity must be from 0 to 1"))
    }
}

/// The AI providers to use, if any.
#[derive(Default)]
pub struct Ai {
    pub assistant: Option<Box<dyn Assistant>>,
    pub embedder: Option<Box<dyn Embedder>>,
}

impl Config {
    /// Reads `.tracker` in `root`. No file means default settings.
    pub fn load(root: &Path) -> anyhow::Result<Self> {
        let path = root.join(FILE);
        let text = match std::fs::read_to_string(&path) {
            Ok(text) => text,
            Err(e) if e.kind() == std::io::ErrorKind::NotFound => return Ok(Self::default()),
            Err(e) => return Err(e).with_context(|| format!("reading {}", path.display())),
        };
        toml::from_str(&text).map_err(|e| {
            // Not the error's own text: it quotes the line, which could be a
            // key put here by mistake, and this ends up in logs.
            let start = e.span().map_or(0, |span| span.start);
            let line = text[..start].matches('\n').count() + 1;
            anyhow::anyhow!("{} line {line}: {}", path.display(), e.message())
        })
    }
}

impl AiConfig {
    /// Sets up the configured providers; sends nothing. `env` looks up
    /// environment variables. A missing API key only turns that part off, so
    /// that the notes stay available.
    pub fn connect(&self, env: impl Fn(&str) -> Option<String>) -> anyhow::Result<Ai> {
        let key = |provider: Provider, part: &str| {
            let variable = provider.key_variable();
            let key = env(variable).filter(|key| !key.is_empty());
            if key.is_none() {
                tracing::warn!("AI {part} is off: {FILE} asks for it, but {variable} isn't set");
            }
            key
        };
        let mut ai = Ai::default();
        if let Some(config) = &self.assistant
            && let Some(key) = key(config.provider, "assistant")
        {
            let assistant = config.provider.assistant(&key, config.model.as_deref());
            ai.assistant = Some(assistant.with_context(|| format!("[ai.assistant] in {FILE}"))?);
        }
        if let Some(config) = &self.embeddings
            && let Some(key) = key(config.provider, "embeddings")
        {
            let embedder = config.provider.embedder(&key, config.model.as_deref());
            ai.embedder = Some(embedder.with_context(|| format!("[ai.embeddings] in {FILE}"))?);
        }
        Ok(ai)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn load(text: &str) -> anyhow::Result<Config> {
        let dir = tempfile::tempdir().unwrap();
        std::fs::write(dir.path().join(FILE), text).unwrap();
        Config::load(dir.path())
    }

    const BOTH: &str = r#"
        [ai.assistant]
        provider = "claude"
        model = "claude-sonnet-5-6"

        [ai.embeddings]
        provider = "gemini"
    "#;

    #[test]
    fn everything_is_optional() {
        let dir = tempfile::tempdir().unwrap();
        assert_eq!(Config::load(dir.path()).unwrap(), Config::default());
        assert_eq!(load("").unwrap(), Config::default());
        assert_eq!(load("[ai]").unwrap(), Config::default());
    }

    #[test]
    fn reads_the_ai_settings() {
        let ai = load(BOTH).unwrap().ai;
        assert_eq!(
            ai.assistant,
            Some(ModelConfig {
                provider: Provider::Claude,
                model: Some("claude-sonnet-5-6".into())
            })
        );
        assert_eq!(
            ai.embeddings,
            Some(EmbeddingsConfig {
                provider: Provider::Gemini,
                model: None,
                min_similarity: crate::related::MIN_SIMILARITY,
            })
        );
        for (text, expected) in [("0.72", 0.72), ("1", 1.0)] {
            let text = format!("[ai.embeddings]\nprovider = \"gemini\"\nmin_similarity = {text}");
            let embeddings = load(&text).unwrap().ai.embeddings.unwrap();
            assert_eq!(embeddings.min_similarity, expected);
        }
    }

    #[test]
    fn mistakes_are_errors_that_do_not_quote_the_file() {
        for (text, expected) in [
            (
                "[ai.assistant]\nprovider = \"claude\"\napi_key = \"sk-secret\"",
                "line 3: unknown field `api_key`",
            ),
            (
                "[ai.assistant]\nprovider = \"eliza\"",
                "line 2: unknown variant `eliza`",
            ),
            (
                "[ai.embeddings]\nprovider = \"gemini\"\nmin_similarity = 50",
                "line 3: min_similarity must be from 0 to 1",
            ),
            ("[ia]", "line 1: unknown field `ia`"),
        ] {
            let err = load(text).unwrap_err().to_string();
            assert!(err.contains(expected), "{err}");
            assert!(!err.contains("sk-secret"), "{err}");
        }
    }

    #[test]
    fn an_unreadable_file_is_an_error() {
        let dir = tempfile::tempdir().unwrap();
        std::fs::create_dir(dir.path().join(FILE)).unwrap();
        let err = Config::load(dir.path()).unwrap_err().to_string();
        assert!(err.starts_with("reading "), "{err}");
    }

    #[test]
    fn connects_what_is_configured_and_has_a_key() {
        let config = load(BOTH).unwrap().ai;
        let ai = config.connect(|_| Some("key".into())).unwrap();
        assert!(ai.assistant.is_some());
        assert_eq!(ai.embedder.unwrap().model(), "gemini-embedding-2");

        let gemini_only = |name: &str| (name == "GEMINI_API_KEY").then(|| "key".into());
        let ai = config.connect(gemini_only).unwrap();
        assert!(ai.assistant.is_none());
        assert!(ai.embedder.is_some());

        // Docker Compose passes unset variables on as empty ones.
        let ai = config.connect(|_| Some(String::new())).unwrap();
        assert!(ai.assistant.is_none() && ai.embedder.is_none());

        // Keys alone turn nothing on.
        let ai = AiConfig::default().connect(|_| Some("key".into())).unwrap();
        assert!(ai.assistant.is_none() && ai.embedder.is_none());
    }

    #[test]
    fn a_provider_without_embeddings_is_an_error() {
        let config = load("[ai.embeddings]\nprovider = \"claude\"").unwrap().ai;
        let err = config.connect(|_| Some("key".into())).err().unwrap();
        assert_eq!(
            format!("{err:#}"),
            "[ai.embeddings] in .tracker: claude has no embedding model"
        );
    }
}
