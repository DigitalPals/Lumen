use std::{error::Error as StdError, time::Duration};

use thiserror::Error;

pub(crate) fn error_chain(e: &dyn StdError) -> String {
    let mut msg = e.to_string();
    let mut source = e.source();
    while let Some(cause) = source {
        msg.push_str(": ");
        msg.push_str(&cause.to_string());
        source = cause.source();
    }
    msg
}

/// Errors that can occur while fetching news feeds.
#[derive(Error, Debug)]
pub enum Error {
    /// HTTP request to the feed failed.
    #[error("HTTP request to {provider} failed: {source}")]
    Http {
        /// Name of the feed provider that failed.
        provider: &'static str,
        /// The underlying HTTP error.
        #[source]
        source: reqwest::Error,
    },

    /// Feed provider returned an error status.
    #[error("{provider} returned HTTP {status}")]
    ProviderStatus {
        /// Name of the feed provider.
        provider: &'static str,
        /// HTTP status code returned.
        status: reqwest::StatusCode,
    },

    /// Feed rate limit exceeded.
    #[error("{provider} rate limit exceeded")]
    RateLimited {
        /// Name of the rate-limited provider.
        provider: &'static str,
        /// Server-suggested wait before retrying, when provided.
        retry_after: Option<Duration>,
    },

    /// Cannot parse the feed response.
    #[error("cannot parse {provider} response: {reason}")]
    Parse {
        /// Name of the feed provider.
        provider: &'static str,
        /// Description of the parse failure.
        reason: String,
    },
}

impl Error {
    pub(crate) fn http(provider: &'static str, source: reqwest::Error) -> Self {
        Self::Http { provider, source }
    }

    pub(crate) fn status(provider: &'static str, status: reqwest::StatusCode) -> Self {
        if status == reqwest::StatusCode::TOO_MANY_REQUESTS {
            Self::RateLimited {
                provider,
                retry_after: None,
            }
        } else {
            Self::ProviderStatus { provider, status }
        }
    }

    pub(crate) fn rate_limited(provider: &'static str, retry_after: Option<Duration>) -> Self {
        Self::RateLimited {
            provider,
            retry_after,
        }
    }

    pub(crate) fn parse(provider: &'static str, reason: impl Into<String>) -> Self {
        Self::Parse {
            provider,
            reason: reason.into(),
        }
    }

    /// Whether retrying within the same refresh makes sense. Rate limits
    /// are deliberately excluded: retrying against a limited IP only
    /// extends the block, so the polling loop handles them with a global
    /// cooldown instead.
    pub(crate) fn is_retryable(&self) -> bool {
        match self {
            Self::Http { source, .. } => {
                source.is_timeout() || source.is_connect() || source.is_request()
            }
            Self::ProviderStatus { status, .. } => status.is_server_error(),
            Self::RateLimited { .. } | Self::Parse { .. } => false,
        }
    }
}

/// Result type alias for breaking news operations.
pub type Result<T> = std::result::Result<T, Error>;
