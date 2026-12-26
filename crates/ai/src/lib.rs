//! AI providers behind provider-neutral interfaces (D-018, D-039).
//!
//! - [`Assistant`] answers questions.
//! - [`Embedder`] turns pieces of text into vectors.
//!
//! They are separate because not every provider has both: Anthropic has no
//! embedding model. The rest of Tracker uses only the traits and gets its
//! implementations from [`Provider`], so nothing else knows who answers.
//!
//! To add a provider: write a module that implements one or both traits, and
//! add a variant to [`Provider`]. The compiler points at the places to fill in.
//!
//! **Everything passed to these traits leaves the server.** Pass only what the
//! request needs (D-014, D-041). Nothing here reads notes, or environment variables.

mod claude;
mod error;
mod gemini;
#[cfg(test)]
mod testing;

use std::fmt;
use std::str::FromStr;

use async_trait::async_trait;
use serde::Deserialize;

pub use claude::Claude;
pub use error::{Error, Result};
pub use gemini::{Gemini, GeminiEmbedder};

/// Answers questions.
#[async_trait]
pub trait Assistant: Send + Sync {
    /// Answers one question. Nothing is remembered between calls.
    ///
    /// This can take minutes, as the models think before they answer.
    async fn ask(&self, question: &Question) -> Result<Answer>;
}

#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct Question {
    /// How to answer: role, tone, format. Written by Tracker. Notes belong in
    /// `context`, so that text in a note isn't taken for Tracker's instructions.
    pub instructions: Option<String>,
    /// What to answer from, such as notes, in parts. Sent before the question.
    /// Providers charge much less for a beginning they've seen shortly before,
    /// up to the first difference: put the parts that change most often last.
    pub context: Vec<String>,
    /// The question.
    pub text: String,
    /// A short answer soon is better than a thorough one: think little.
    pub quick: bool,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Answer {
    /// Never empty; usually Markdown.
    pub text: String,
    /// The answer was cut off at the length limit.
    pub truncated: bool,
    /// The model that answered, which may not be the one asked for.
    pub model: String,
    pub usage: Usage,
}

/// Billed tokens. Output includes the model's thinking.
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq)]
pub struct Usage {
    /// Includes `cached_tokens`.
    pub input_tokens: u64,
    /// Input that the provider still had from an earlier request, for a
    /// fraction of the price.
    pub cached_tokens: u64,
    pub output_tokens: u64,
}

/// Turns pieces of text into vectors, so that texts with a similar meaning
/// have a high dot product.
#[async_trait]
pub trait Embedder: Send + Sync {
    /// The embedding model. Vectors from different models, or of different
    /// lengths, can't be compared: store this with them, and embed everything
    /// again when it changes.
    fn model(&self) -> &str;

    /// The length of every vector.
    fn dimensions(&self) -> usize;

    /// One vector per text, in the same order, each of length 1 (normalized).
    ///
    /// Models have an input limit, and may silently ignore text beyond it, so
    /// split long texts first.
    async fn embed(&self, texts: &[String], purpose: Purpose) -> Result<Vec<Vec<f32>>>;
}

/// What a vector is for. Models embed a question differently from the text
/// that answers it, so that the two end up close together.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Purpose {
    /// Text to be found later.
    Document,
    /// A search for documents.
    Query,
}

/// The providers Tracker knows, by the name used to select them.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum Provider {
    Claude,
    Gemini,
}

impl Provider {
    pub const ALL: [Self; 2] = [Self::Claude, Self::Gemini];

    pub fn name(self) -> &'static str {
        match self {
            Self::Claude => "claude",
            Self::Gemini => "gemini",
        }
    }

    /// The environment variable that users keep this provider's API key in.
    pub fn key_variable(self) -> &'static str {
        match self {
            Self::Claude => "ANTHROPIC_API_KEY",
            Self::Gemini => "GEMINI_API_KEY",
        }
    }

    /// The model that answers questions if none is chosen.
    pub fn default_model(self) -> &'static str {
        match self {
            Self::Claude => claude::DEFAULT_MODEL,
            Self::Gemini => gemini::DEFAULT_MODEL,
        }
    }

    /// The model for [`Question::quick`] questions if none is chosen: fast and cheap.
    pub fn default_quick_model(self) -> &'static str {
        match self {
            Self::Claude => claude::DEFAULT_QUICK_MODEL,
            Self::Gemini => gemini::DEFAULT_QUICK_MODEL,
        }
    }

    /// The embedding model if none is chosen. `None` if the provider has none.
    pub fn default_embedding_model(self) -> Option<&'static str> {
        match self {
            Self::Claude => None,
            Self::Gemini => Some(gemini::DEFAULT_EMBEDDING_MODEL),
        }
    }

    /// An assistant using `model`, or the provider's default.
    pub fn assistant(self, api_key: &str, model: Option<&str>) -> Result<Box<dyn Assistant>> {
        Ok(match self {
            Self::Claude => Box::new(Claude::new(api_key, model)?),
            Self::Gemini => Box::new(Gemini::new(api_key, model)?),
        })
    }

    /// An embedder using `model`, or the provider's default.
    /// [`Error::NoEmbeddings`] if the provider has none.
    pub fn embedder(self, api_key: &str, model: Option<&str>) -> Result<Box<dyn Embedder>> {
        match self {
            Self::Claude => Err(Error::NoEmbeddings(self)),
            Self::Gemini => Ok(Box::new(GeminiEmbedder::new(api_key, model)?)),
        }
    }
}

impl fmt::Display for Provider {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.write_str(self.name())
    }
}

impl FromStr for Provider {
    type Err = Error;

    fn from_str(s: &str) -> Result<Self> {
        Self::ALL
            .into_iter()
            .find(|p| p.name().eq_ignore_ascii_case(s))
            .ok_or_else(|| Error::UnknownProvider(s.to_owned()))
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn providers_are_selected_by_name() {
        for provider in Provider::ALL {
            assert_eq!(provider.to_string().parse::<Provider>().unwrap(), provider);
        }
        assert_eq!("Claude".parse::<Provider>().unwrap(), Provider::Claude);
        let err = "eliza".parse::<Provider>().unwrap_err();
        assert_eq!(
            err.to_string(),
            "unknown AI provider `eliza` (known: claude, gemini)"
        );
    }

    #[test]
    fn every_provider_has_an_assistant() {
        for provider in Provider::ALL {
            assert!(provider.assistant("key", None).is_ok());
            assert!(provider.assistant("key", Some("some-model")).is_ok());
        }
    }

    #[test]
    fn a_key_that_cannot_be_sent_is_a_config_error() {
        for provider in Provider::ALL {
            let err = provider.assistant("bad\nkey", None).err().unwrap();
            assert!(matches!(err, Error::Config(_)), "{provider}: {err:?}");
            assert!(!err.to_string().contains("bad"), "{provider}: {err}");
        }
    }

    #[test]
    fn default_models_are_the_ones_used() {
        for provider in Provider::ALL {
            assert!(provider.default_model().starts_with(provider.name()));
            assert!(provider.default_quick_model().starts_with(provider.name()));
            let embedder = provider.embedder("key", None).ok();
            let used = embedder.as_ref().map(|e| e.model());
            assert_eq!(provider.default_embedding_model(), used);
        }
    }

    #[test]
    fn only_some_providers_have_embeddings() {
        assert!(Provider::Gemini.embedder("key", None).is_ok());
        let err = Provider::Claude.embedder("key", None).err().unwrap();
        assert_eq!(err.to_string(), "claude has no embedding model");
    }
}
