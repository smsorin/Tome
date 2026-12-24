use std::time::Duration;

use crate::Provider;

/// What can go wrong, in terms of what the caller can do about it.
#[derive(Debug, thiserror::Error)]
pub enum Error {
    #[error("unknown AI provider `{0}` (known: {known})", known = Provider::ALL.map(Provider::name).join(", "))]
    UnknownProvider(String),
    #[error("{0} has no embedding model")]
    NoEmbeddings(Provider),
    #[error("AI provider setup: {0}")]
    Config(String),
    #[error("the AI provider rejected the API key: {0}")]
    Auth(String),
    /// Too many requests, or the quota is used up.
    #[error("the AI provider's rate limit is reached: {message}")]
    RateLimited {
        message: String,
        /// How long the provider asks to wait, if it says.
        retry_after: Option<Duration>,
    },
    /// The provider can't be reached or is overloaded. Trying later may work.
    #[error("the AI provider is unavailable: {0}")]
    Unavailable(String),
    /// The request worked, but the model declined or returned no text.
    #[error("the AI model gave no answer: {0}")]
    NoAnswer(String),
    /// Anything else, such as an unknown model or an unreadable response.
    #[error("the AI provider returned an error: {0}")]
    Api(String),
}

pub type Result<T> = std::result::Result<T, Error>;

impl Error {
    /// The error for an HTTP error status. Providers agree on these.
    pub(crate) fn from_status(status: u16, message: String, retry_after: Option<Duration>) -> Self {
        match status {
            401 | 403 => Self::Auth(message),
            429 => Self::RateLimited {
                message,
                retry_after,
            },
            408 | 500.. => Self::Unavailable(message),
            _ => Self::Api(message),
        }
    }
}
