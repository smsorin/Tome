//! Settings of a notes directory: the TOML file `.tracker` in its root (D-040).
//!
//! The file is versioned with the notes, so it must not hold secrets: API
//! keys come from environment variables.

use std::collections::HashSet;
use std::path::Path;
use std::sync::Arc;

use ai::{Assistant, Provider};
use anyhow::Context;
use serde::de::Error;
use serde::{Deserialize, Deserializer};

use crate::related::Related;

pub const FILE: &str = ".tracker";

/// For settings that are on unless they say otherwise.
fn yes() -> bool {
    true
}

/// Everything is optional, but a misspelt setting is an error.
#[derive(Debug, Default, PartialEq, Deserialize)]
#[serde(default, deny_unknown_fields)]
pub struct Config {
    pub ai: AiConfig,
    pub spelling: SpellingConfig,
}

/// On by default: it needs nothing else, and sends nothing anywhere.
#[derive(Debug, PartialEq, Deserialize)]
#[serde(default, deny_unknown_fields)]
pub struct SpellingConfig {
    pub enabled: bool,
    /// More words that are right.
    pub words: Vec<String>,
}

impl Default for SpellingConfig {
    fn default() -> Self {
        Self {
            enabled: true,
            words: Vec::new(),
        }
    }
}

/// Without a section, that part of the AI integration is off.
#[derive(Debug, Default, PartialEq, Deserialize)]
#[serde(default, deny_unknown_fields)]
pub struct AiConfig {
    pub assistant: Option<ModelConfig>,
    pub embeddings: Option<EmbeddingsConfig>,
    pub fragments: FragmentsConfig,
    /// The fast model that ranks the fragments.
    pub ranking: Option<ModelConfig>,
}

/// Showing fragments of other notes while writing (D-063). On by default, but
/// needs the embeddings.
#[derive(Debug, PartialEq, Deserialize)]
#[serde(default, deny_unknown_fields)]
pub struct FragmentsConfig {
    pub enabled: bool,
}

impl Default for FragmentsConfig {
    fn default() -> Self {
        Self { enabled: true }
    }
}

#[derive(Debug, PartialEq, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct ModelConfig {
    /// `false` switches it off and keeps the rest for later.
    #[serde(default = "yes")]
    pub enabled: bool,
    pub provider: Provider,
    /// The provider's default if left out.
    pub model: Option<String>,
}

#[derive(Debug, Clone, PartialEq, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct EmbeddingsConfig {
    /// As for the assistant.
    #[serde(default = "yes")]
    pub enabled: bool,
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

/// What `.tracker` sets up. Replaced as a whole when the settings change.
#[derive(Default)]
pub struct Services {
    /// To ask about the notes (D-046).
    pub assistant: Option<Box<dyn Assistant>>,
    /// Finds related pages (D-041).
    pub related: Option<Arc<Related>>,
    /// What `related` was made from.
    pub embeddings: Option<EmbeddingsConfig>,
    /// Show fragments found with `related` while writing.
    pub fragments: bool,
    /// Ranks them.
    pub ranking: Option<Box<dyn Assistant>>,
    /// The words added to the dictionaries, in lowercase. `None`: the
    /// spelling isn't checked (D-061).
    pub words: Option<HashSet<String>>,
}

/// Leaves out what the file says from serde's "unknown field `x`, expected
/// `y`" and the like, and keeps what was expected: `x` could be a key.
fn without_found(message: &str) -> String {
    // The last one, as what was found can contain anything.
    match message.rsplit_once(", expected ") {
        Some((found, expected)) => {
            let problem = found.split(['`', '"']).next().unwrap_or_default();
            format!("{}, expected {expected}", problem.trim_end())
        }
        None => message.to_owned(),
    }
}

impl Config {
    /// The text of `.tracker` in `root`, if there is one.
    pub fn read(root: &Path) -> anyhow::Result<Option<String>> {
        let path = root.join(FILE);
        match std::fs::read_to_string(&path) {
            Ok(text) => Ok(Some(text)),
            Err(e) if e.kind() == std::io::ErrorKind::NotFound => Ok(None),
            Err(e) => Err(e).with_context(|| format!("reading {}", path.display())),
        }
    }

    /// An error is the line with the mistake, and what's wrong.
    pub fn parse(text: &str) -> Result<Self, String> {
        toml::from_str(text).map_err(|e| {
            // Not the error's own text: it quotes the line, which could be a
            // key put here by mistake, and this ends up in logs.
            let start = e.span().map_or(0, |span| span.start);
            let line = text[..start].matches('\n').count() + 1;
            format!("line {line}: {}", without_found(e.message()))
        })
    }

    /// Reads `.tracker` in `root`. No file means default settings.
    pub fn load(root: &Path) -> anyhow::Result<Self> {
        let text = Self::read(root)?.unwrap_or_default();
        Self::parse(&text).map_err(|e| anyhow::anyhow!("{} {e}", root.join(FILE).display()))
    }

    /// Sets up what's configured; sends nothing. `env` looks up environment
    /// variables. A missing API key only turns that part off, so that the
    /// notes stay available. If the embeddings are set up as in `before`,
    /// those are kept, with their vectors.
    pub fn connect(
        &self,
        env: impl Fn(&str) -> Option<String>,
        before: &Services,
    ) -> anyhow::Result<Services> {
        let key = |provider: Provider, part: &str| {
            let variable = provider.key_variable();
            let key = env(variable).filter(|key| !key.is_empty());
            if key.is_none() {
                tracing::warn!("AI {part} is off: {FILE} asks for it, but {variable} isn't set");
            }
            key
        };
        let mut services = Services::default();
        if self.spelling.enabled {
            let words = self.spelling.words.iter().map(|w| w.to_lowercase());
            services.words = Some(words.collect());
        }
        if let Some(config) = self.ai.assistant.as_ref().filter(|c| c.enabled)
            && let Some(key) = key(config.provider, "assistant")
        {
            let assistant = config.provider.assistant(&key, config.model.as_deref());
            services.assistant =
                Some(assistant.with_context(|| format!("[ai.assistant] in {FILE}"))?);
        }
        if let Some(config) = self.ai.embeddings.as_ref().filter(|c| c.enabled)
            && let Some(key) = key(config.provider, "embeddings")
        {
            let embedder = config.provider.embedder(&key, config.model.as_deref());
            let embedder = embedder.with_context(|| format!("[ai.embeddings] in {FILE}"))?;
            services.embeddings = Some(config.clone());
            services.related = Some(
                if before.embeddings == services.embeddings
                    && let Some(related) = &before.related
                {
                    related.clone()
                } else {
                    let mut related = Related::new(embedder)?;
                    related.min_similarity = config.min_similarity;
                    Arc::new(related)
                },
            );
        }
        services.fragments = self.ai.fragments.enabled && services.related.is_some();
        if let Some(config) = self.ai.ranking.as_ref().filter(|c| c.enabled)
            && services.fragments
            && let Some(key) = key(config.provider, "ranking")
        {
            let model = config.model.as_deref();
            let model = model.unwrap_or(config.provider.default_quick_model());
            let ranking = config.provider.assistant(&key, Some(model));
            services.ranking = Some(ranking.with_context(|| format!("[ai.ranking] in {FILE}"))?);
        }
        Ok(services)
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
                enabled: true,
                provider: Provider::Claude,
                model: Some("claude-sonnet-5-6".into())
            })
        );
        assert_eq!(
            ai.embeddings,
            Some(EmbeddingsConfig {
                enabled: true,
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
        let fields = "expected one of `enabled`, `provider`, `model`";
        let providers = "expected `claude` or `gemini`";
        for (text, expected) in [
            // A key can end up as any part of the file.
            (
                "[ai.assistant]\nprovider = \"claude\"\napi_key = \"sk-secret\"",
                format!("line 3: unknown field, {fields}"),
            ),
            (
                "[ai.assistant]\nsk-secret = 1",
                format!("line 2: unknown field, {fields}"),
            ),
            (
                "[ai.assistant]\nprovider = \"sk-secret\"",
                format!("line 2: unknown variant, {providers}"),
            ),
            (
                "[ai.assistant]\nprovider = \"a, expected sk-secret\"",
                format!("line 2: unknown variant, {providers}"),
            ),
            (
                "[ai.assistant]\nprovider = \"claude\"\nenabled = \"sk-secret\"",
                "line 3: invalid type: string, expected a boolean".into(),
            ),
            (
                "[spelling]\nenabled = 123456",
                "line 2: invalid type: integer, expected a boolean".into(),
            ),
            // These name only the setting.
            (
                "[ai.assistant]\nmodel = \"sk-secret\"",
                "line 1: missing field `provider`".into(),
            ),
            (
                "[ai.embeddings]\nprovider = \"gemini\"\nmin_similarity = 50",
                "line 3: min_similarity must be from 0 to 1".into(),
            ),
            (
                "[ia]",
                "line 1: unknown field, expected `ai` or `spelling`".into(),
            ),
        ] {
            let err = load(text).unwrap_err().to_string();
            assert!(err.ends_with(&expected), "{err}");
            assert!(!err.contains("secret") && !err.contains("123456"), "{err}");
        }
        // Not valid TOML at all.
        for text in [
            "sk-secret",
            "a = sk-secret",
            "a = \"sk-secret",
            "sk-secret = 1\nsk-secret = 2",
        ] {
            let err = load(text).unwrap_err().to_string();
            assert!(!err.contains("secret"), "{err}");
        }
    }

    #[test]
    fn fragments_need_embeddings_and_ranking_needs_fragments() {
        let on = |text: &str| {
            let config = load(text).unwrap();
            let services = config.connect(|_| Some("key".into()), &Services::default());
            let services = services.unwrap();
            (services.fragments, services.ranking.is_some())
        };
        let ranking = "[ai.ranking]\nprovider = \"claude\"\n";
        let embeddings = "[ai.embeddings]\nprovider = \"gemini\"\n";
        let off = "[ai.fragments]\nenabled = false\n";
        assert_eq!(on(ranking), (false, false));
        assert_eq!(on(embeddings), (true, false));
        assert_eq!(on(&format!("{embeddings}{ranking}")), (true, true));
        assert_eq!(on(&format!("{embeddings}{ranking}{off}")), (false, false));
    }

    #[test]
    fn spelling_is_on_unless_switched_off() {
        let words = |text: &str| {
            let config = load(text).unwrap();
            config
                .connect(|_| None, &Services::default())
                .unwrap()
                .words
        };
        assert_eq!(words(""), Some(HashSet::new()));
        let own = words("[spelling]\nwords = [\"Traefik\"]").unwrap();
        assert!(own.contains("traefik"));
        assert_eq!(words("[spelling]\nenabled = false"), None);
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
        let none = Services::default();
        let config = load(BOTH).unwrap();
        let all = config.connect(|_| Some("key".into()), &none).unwrap();
        assert!(all.assistant.is_some());
        let related = all.related.as_ref().unwrap();
        assert_eq!(related.status().model, "gemini-embedding-2");

        let gemini_only = |name: &str| (name == "GEMINI_API_KEY").then(|| "key".into());
        let services = config.connect(gemini_only, &all).unwrap();
        assert!(services.assistant.is_none());
        let kept = services.related.unwrap();
        assert!(Arc::ptr_eq(&kept, related), "the same settings");
        let other = BOTH.replace("\"gemini\"", "\"gemini\"\nmin_similarity = 0.7");
        let other = load(&other).unwrap().connect(gemini_only, &all).unwrap();
        let other = other.related.unwrap();
        assert!(!Arc::ptr_eq(&other, related));
        assert_eq!(other.min_similarity, 0.7);

        let is_off = |services: Services| {
            assert!(services.assistant.is_none() && services.related.is_none());
        };
        // Docker Compose passes unset variables on as empty ones.
        is_off(config.connect(|_| Some(String::new()), &all).unwrap());
        // Switched off, with the rest still there.
        let off = BOTH.replace("provider", "enabled = false\nprovider");
        let off = load(&off).unwrap();
        is_off(off.connect(|_| Some("key".into()), &all).unwrap());
        // Keys alone turn nothing on.
        let nothing = Config::default();
        is_off(nothing.connect(|_| Some("key".into()), &all).unwrap());
    }

    #[test]
    fn a_provider_without_embeddings_is_an_error() {
        let config = load("[ai.embeddings]\nprovider = \"claude\"").unwrap();
        let result = config.connect(|_| Some("key".into()), &Services::default());
        let err = result.err().unwrap();
        assert_eq!(
            format!("{err:#}"),
            "[ai.embeddings] in .tracker: claude has no embedding model"
        );
    }
}
