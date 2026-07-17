//! Raw wire types for the Kimi Code usage endpoint.

use serde::Deserialize;

/// Response from `GET /coding/v1/usages`.
#[derive(Debug, Deserialize)]
pub(crate) struct UsageResponse {
    /// Account and membership metadata.
    pub user: Option<RawUser>,
    /// Weekly subscription quota summary.
    pub usage: Option<RawUsageRow>,
    /// Additional rate-limit windows (e.g. the rolling 5-hour window).
    #[serde(default)]
    pub limits: Vec<RawLimit>,
    /// Extra Usage (pay-as-you-go) wallet.
    #[serde(rename = "boosterWallet")]
    pub booster_wallet: Option<RawBoosterWallet>,
}

#[derive(Debug, Deserialize)]
pub(crate) struct RawUser {
    pub membership: Option<RawMembership>,
}

#[derive(Debug, Deserialize)]
pub(crate) struct RawMembership {
    /// Membership tier (e.g. "LEVEL_ADVANCED").
    pub level: Option<String>,
}

/// A number on the wire as either a JSON number or a numeric string
/// (the API ships both, e.g. `"used": "7"`).
#[derive(Debug, Clone, Deserialize)]
#[serde(untagged)]
pub(crate) enum LenientNumber {
    Number(f64),
    Text(String),
}

impl LenientNumber {
    pub(crate) fn as_f64(&self) -> Option<f64> {
        match self {
            Self::Number(value) => Some(*value),
            Self::Text(text) => text.trim().parse().ok(),
        }
    }

    pub(crate) fn as_i64(&self) -> Option<i64> {
        self.as_f64().map(|value| value as i64)
    }
}

/// Quota counters shared by the summary row and per-window details.
#[derive(Debug, Clone, Default, Deserialize)]
pub(crate) struct RawUsageRow {
    pub used: Option<LenientNumber>,
    pub limit: Option<LenientNumber>,
    pub remaining: Option<LenientNumber>,
    pub name: Option<String>,
    pub title: Option<String>,
    /// Reset time as an RFC 3339 timestamp; the API has shipped several
    /// spellings.
    #[serde(
        rename = "reset_at",
        alias = "resetAt",
        alias = "reset_time",
        alias = "resetTime"
    )]
    pub reset_at: Option<String>,
    /// Reset time as seconds from now.
    #[serde(rename = "reset_in", alias = "resetIn", alias = "ttl")]
    pub reset_in: Option<LenientNumber>,
}

/// A single entry of the `limits` array.
#[derive(Debug, Deserialize)]
pub(crate) struct RawLimit {
    /// Usage counters inlined on the item (used when `detail` is absent).
    pub used: Option<LenientNumber>,
    pub limit: Option<LenientNumber>,
    pub remaining: Option<LenientNumber>,
    pub name: Option<String>,
    pub title: Option<String>,
    #[serde(
        rename = "reset_at",
        alias = "resetAt",
        alias = "reset_time",
        alias = "resetTime"
    )]
    pub reset_at: Option<String>,
    #[serde(rename = "reset_in", alias = "resetIn", alias = "ttl")]
    pub reset_in: Option<LenientNumber>,
    /// Usage counters nested under `detail`.
    pub detail: Option<RawUsageRow>,
    /// Window length, when reported.
    pub window: Option<RawWindow>,
    pub scope: Option<String>,
}

impl RawLimit {
    /// Effective usage counters: the nested `detail` row when present,
    /// otherwise the fields inlined on the item itself.
    pub(crate) fn counters(&self) -> RawUsageRow {
        self.detail.clone().unwrap_or_else(|| RawUsageRow {
            used: self.used.clone(),
            limit: self.limit.clone(),
            remaining: self.remaining.clone(),
            name: self.name.clone(),
            title: self.title.clone(),
            reset_at: self.reset_at.clone(),
            reset_in: self.reset_in.clone(),
        })
    }
}

/// Window length descriptor attached to a `limits` entry.
#[derive(Debug, Deserialize)]
pub(crate) struct RawWindow {
    pub duration: Option<LenientNumber>,
    /// e.g. "TIME_UNIT_MINUTE" / "TIME_UNIT_HOUR" / "TIME_UNIT_DAY".
    #[serde(rename = "timeUnit")]
    pub time_unit: Option<String>,
}

/// Extra Usage wallet (balance shared with the Kimi membership).
#[derive(Debug, Deserialize)]
pub(crate) struct RawBoosterWallet {
    pub balance: Option<RawBalance>,
    #[serde(rename = "monthlyChargeLimit")]
    pub monthly_charge_limit: Option<RawMoney>,
    #[serde(rename = "monthlyUsed")]
    pub monthly_used: Option<RawMoney>,
    #[serde(rename = "monthlyChargeLimitEnabled", default)]
    pub monthly_charge_limit_enabled: bool,
}

#[derive(Debug, Deserialize)]
pub(crate) struct RawBalance {
    #[serde(rename = "type")]
    pub kind: Option<String>,
    /// Total topped-up amount, in fixed-point micro-cents (raw / 1e6 = cents).
    pub amount: Option<LenientNumber>,
    /// Balance still available, same fixed-point unit as `amount`.
    #[serde(rename = "amountLeft")]
    pub amount_left: Option<LenientNumber>,
}

#[derive(Debug, Deserialize)]
pub(crate) struct RawMoney {
    #[serde(rename = "priceInCents")]
    pub price_in_cents: Option<LenientNumber>,
    pub currency: Option<String>,
}
