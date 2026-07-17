//! Kimi Code usage provider.
//!
//! Fetches membership quota windows (weekly quota, rolling 5-hour window)
//! and the Extra Usage balance from the Kimi Code usage endpoint, using the
//! OAuth access token the Kimi Code CLI stores locally. This is the same
//! endpoint the CLI's own `/usage` screen reads; it is not part of the
//! public API surface and may change without notice.

mod parse;
mod types;

use std::path::PathBuf;

use async_trait::async_trait;
use reqwest::StatusCode;

use super::UsageProvider;
use crate::{
    credentials,
    error::{Error, Result},
    model::{ProviderKind, ProviderUsage},
};

const PROVIDER: &str = "Kimi";
const DEFAULT_BASE_URL: &str = "https://api.kimi.com/coding/v1";

/// Usage provider for Kimi Code (Kimi membership subscriptions).
pub struct KimiProvider {
    credentials_path: Option<PathBuf>,
}

impl KimiProvider {
    /// Creates a provider reading credentials from the given path, or the
    /// default Kimi Code location when `None`.
    pub fn new(credentials_path: Option<PathBuf>) -> Self {
        Self { credentials_path }
    }
}

/// Usage endpoint URL: `$KIMI_CODE_BASE_URL/usages` when set, otherwise the
/// managed Kimi Code API.
fn usage_url() -> String {
    let base = std::env::var("KIMI_CODE_BASE_URL")
        .ok()
        .filter(|value| !value.is_empty())
        .unwrap_or_else(|| DEFAULT_BASE_URL.to_owned());
    format!("{}/usages", base.trim_end_matches('/'))
}

#[async_trait]
impl UsageProvider for KimiProvider {
    fn kind(&self) -> ProviderKind {
        ProviderKind::Kimi
    }

    async fn fetch(&self, client: &reqwest::Client) -> Result<ProviderUsage> {
        let creds = credentials::load_kimi(self.credentials_path.as_deref()).await?;

        let response = client
            .get(usage_url())
            .bearer_auth(&creds.access_token)
            .header(reqwest::header::ACCEPT, "application/json")
            .send()
            .await
            .map_err(|err| Error::http(PROVIDER, err))?;

        match response.status() {
            StatusCode::TOO_MANY_REQUESTS => return Err(Error::RateLimited { provider: PROVIDER }),
            StatusCode::UNAUTHORIZED | StatusCode::FORBIDDEN => {
                return Err(Error::TokenExpired { provider: PROVIDER });
            }
            status if !status.is_success() => return Err(Error::status(PROVIDER, status)),
            _ => {}
        }

        let usage: types::UsageResponse = response
            .json()
            .await
            .map_err(|err| Error::parse(PROVIDER, err.to_string()))?;

        Ok(parse::to_usage(usage))
    }
}
