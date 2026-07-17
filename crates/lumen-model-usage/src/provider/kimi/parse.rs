use std::time::Duration;

use chrono::{DateTime, Duration as ChronoDuration, Utc};

use super::types::{
    LenientNumber, RawBoosterWallet, RawLimit, RawUsageRow, RawWindow, UsageResponse,
};
use crate::model::{Credits, ProviderUsage, UsageWindow, WindowKind};

const SEVEN_DAYS: Duration = Duration::from_secs(7 * 24 * 60 * 60);
const DAY_SECS: i64 = 24 * 60 * 60;

pub(crate) fn to_usage(response: UsageResponse) -> ProviderUsage {
    let mut windows = Vec::new();

    if let Some(row) = &response.usage
        && let Some(window) = summary_window(row)
    {
        windows.push(window);
    }
    for (index, limit) in response.limits.iter().enumerate() {
        if let Some(window) = limit_window(limit, index) {
            windows.push(window);
        }
    }

    let plan = response
        .user
        .as_ref()
        .and_then(|user| user.membership.as_ref())
        .and_then(|membership| membership.level.as_deref())
        .map(membership_label);

    ProviderUsage {
        plan,
        account: None,
        windows,
        credits: response.booster_wallet.as_ref().and_then(to_credits),
    }
}

/// The top-level `usage` object is the weekly subscription quota.
fn summary_window(row: &RawUsageRow) -> Option<UsageWindow> {
    Some(UsageWindow {
        kind: WindowKind::Weekly,
        label: label_of(row).unwrap_or_else(|| "Weekly limit".to_owned()),
        used_percent: used_percent(row)?,
        window_duration: Some(SEVEN_DAYS),
        resets_at: resets_at(row),
    })
}

fn limit_window(limit: &RawLimit, index: usize) -> Option<UsageWindow> {
    let counters = limit.counters();
    let window_secs = limit.window.as_ref().and_then(window_seconds);
    Some(UsageWindow {
        kind: match window_secs {
            Some(secs) if secs < DAY_SECS => WindowKind::Session,
            Some(_) => WindowKind::Weekly,
            None => WindowKind::Other,
        },
        label: limit_label(limit, index),
        used_percent: used_percent(&counters)?,
        window_duration: window_secs.map(|secs| Duration::from_secs(secs as u64)),
        resets_at: resets_at(&counters),
    })
}

fn label_of(row: &RawUsageRow) -> Option<String> {
    [row.name.as_deref(), row.title.as_deref()]
        .into_iter()
        .flatten()
        .find(|value| !value.is_empty())
        .map(str::to_owned)
}

/// Item-level `name`/`title`/`scope` win over the detail row's, mirroring
/// the CLI's own `/usage` label resolution.
fn limit_label(limit: &RawLimit, index: usize) -> String {
    let detail = limit.detail.as_ref();
    let candidates = [
        limit.name.as_deref(),
        detail.and_then(|row| row.name.as_deref()),
        limit.title.as_deref(),
        detail.and_then(|row| row.title.as_deref()),
        limit.scope.as_deref(),
    ];
    for candidate in candidates.into_iter().flatten() {
        if !candidate.is_empty() {
            return candidate.to_owned();
        }
    }
    if let Some(window) = &limit.window
        && let Some(label) = duration_label(window)
    {
        return label;
    }
    format!("Limit #{}", index + 1)
}

fn num(value: &Option<LenientNumber>) -> Option<f64> {
    value.as_ref().and_then(LenientNumber::as_f64)
}

fn used_percent(row: &RawUsageRow) -> Option<f64> {
    let limit = num(&row.limit).filter(|limit| *limit > 0.0)?;
    let used = num(&row.used).or_else(|| num(&row.remaining).map(|remaining| limit - remaining))?;
    Some((used / limit * 100.0).clamp(0.0, 100.0))
}

fn resets_at(row: &RawUsageRow) -> Option<DateTime<Utc>> {
    if let Some(text) = row.reset_at.as_deref()
        && let Ok(parsed) = DateTime::parse_from_rfc3339(text)
    {
        return Some(parsed.with_timezone(&Utc));
    }
    row.reset_in
        .as_ref()
        .and_then(LenientNumber::as_i64)
        .filter(|secs| *secs > 0)
        .map(|secs| Utc::now() + ChronoDuration::seconds(secs))
}

fn window_seconds(window: &RawWindow) -> Option<i64> {
    let duration = window
        .duration
        .as_ref()
        .and_then(LenientNumber::as_i64)
        .filter(|duration| *duration > 0)?;
    let unit = window.time_unit.as_deref().unwrap_or("");
    Some(if unit.contains("MINUTE") {
        duration * 60
    } else if unit.contains("HOUR") {
        duration * 3600
    } else if unit.contains("DAY") {
        duration * 86400
    } else {
        duration
    })
}

/// Duration-derived label fallback, matching the CLI's `/usage` wording.
fn duration_label(window: &RawWindow) -> Option<String> {
    let duration = window
        .duration
        .as_ref()
        .and_then(LenientNumber::as_i64)
        .filter(|duration| *duration > 0)?;
    let unit = window.time_unit.as_deref().unwrap_or("");
    Some(if unit.contains("MINUTE") {
        if duration >= 60 && duration % 60 == 0 {
            format!("{}h limit", duration / 60)
        } else {
            format!("{duration}m limit")
        }
    } else if unit.contains("HOUR") {
        format!("{duration}h limit")
    } else if unit.contains("DAY") {
        format!("{duration}d limit")
    } else {
        format!("{duration}s limit")
    })
}

/// "LEVEL_ADVANCED" → "Advanced"; anything else passes through unchanged.
fn membership_label(level: &str) -> String {
    match level.strip_prefix("LEVEL_") {
        Some(rest) if !rest.is_empty() => {
            let mut label = rest.to_lowercase();
            if let Some(first) = label.get_mut(0..1) {
                first.make_ascii_uppercase();
            }
            label
        }
        _ => level.to_owned(),
    }
}

/// Extra Usage maps to credits: the wallet balance is what remains, monthly
/// usage and the (optional) monthly spending cap are the used/limit pair.
/// `unlimited` stays false: an absent spending cap does not make the
/// balance itself unlimited.
fn to_credits(wallet: &RawBoosterWallet) -> Option<Credits> {
    let balance = wallet.balance.as_ref()?;
    if balance.kind.as_deref() != Some("BOOSTER") {
        return None;
    }
    if !num(&balance.amount).is_some_and(|amount| amount > 0.0) {
        return None;
    }

    // Wallet amounts are fixed-point micro-cents (raw / 1e6 = cents).
    let remaining = num(&balance.amount_left).unwrap_or(0.0) / 1e6 / 100.0;
    let used = wallet
        .monthly_used
        .as_ref()
        .and_then(|money| num(&money.price_in_cents))
        .map(|cents| cents / 100.0);
    let limit = if wallet.monthly_charge_limit_enabled {
        wallet
            .monthly_charge_limit
            .as_ref()
            .and_then(|money| num(&money.price_in_cents))
            .filter(|cents| *cents > 0.0)
            .map(|cents| cents / 100.0)
    } else {
        None
    };
    let currency = wallet
        .monthly_charge_limit
        .as_ref()
        .and_then(|money| money.currency.clone())
        .or_else(|| {
            wallet
                .monthly_used
                .as_ref()
                .and_then(|money| money.currency.clone())
        });

    Some(Credits {
        used,
        limit,
        remaining: Some(remaining),
        currency,
        unlimited: false,
    })
}

#[cfg(test)]
mod tests {
    use super::*;

    /// Shape captured from a live response (2026-07): counters are numeric
    /// strings on a 0-100 scale, reset times are RFC 3339 under `resetTime`.
    const LIVE_FIXTURE: &str = r#"{
        "user": {
            "userId": "d5vr6d2mvvhpeoq24hog",
            "region": "REGION_OVERSEA",
            "membership": { "level": "LEVEL_ADVANCED" }
        },
        "usage": {
            "limit": "100",
            "used": "1",
            "remaining": "99",
            "resetTime": "2026-07-24T14:03:41.905755Z"
        },
        "limits": [
            {
                "window": { "duration": 300, "timeUnit": "TIME_UNIT_MINUTE" },
                "detail": {
                    "limit": "100",
                    "used": "7",
                    "remaining": "93",
                    "resetTime": "2026-07-17T19:03:41.905755Z"
                }
            }
        ],
        "authentication": { "method": "METHOD_ACCESS_TOKEN", "scope": "FEATURE_CODING" }
    }"#;

    #[test]
    fn live_fixture_parses() {
        let response: UsageResponse = serde_json::from_str(LIVE_FIXTURE).unwrap();
        let usage = to_usage(response);

        assert_eq!(usage.plan.as_deref(), Some("Advanced"));
        assert_eq!(usage.windows.len(), 2);
        assert_eq!(usage.windows[0].kind, WindowKind::Weekly);
        assert_eq!(usage.windows[0].label, "Weekly limit");
        assert_eq!(usage.windows[0].used_percent, 1.0);
        assert!(usage.windows[0].resets_at.is_some());
        assert_eq!(usage.windows[1].kind, WindowKind::Session);
        assert_eq!(usage.windows[1].label, "5h limit");
        assert!((usage.windows[1].used_percent - 7.0).abs() < 1e-9);
        assert_eq!(
            usage.windows[1].window_duration,
            Some(Duration::from_secs(5 * 3600))
        );
        assert!(usage.windows[1].resets_at.is_some());
        assert!(usage.credits.is_none());
    }

    #[test]
    fn booster_wallet_maps_to_credits() {
        let response: UsageResponse = serde_json::from_str(
            r#"{ "boosterWallet": {
                "balance": { "type": "BOOSTER", "amount": 2500000000, "amountLeft": 1200000000 },
                "monthlyChargeLimit": { "priceInCents": 10000, "currency": "CNY" },
                "monthlyUsed": { "priceInCents": 1350, "currency": "CNY" },
                "monthlyChargeLimitEnabled": true
            } }"#,
        )
        .unwrap();
        let usage = to_usage(response);

        let credits = usage.credits.unwrap();
        assert_eq!(credits.used, Some(13.5));
        assert_eq!(credits.limit, Some(100.0));
        assert_eq!(credits.remaining, Some(12.0));
        assert_eq!(credits.currency.as_deref(), Some("CNY"));
        assert!(!credits.unlimited);
    }

    #[test]
    fn plain_numbers_parse_alongside_strings() {
        let response: UsageResponse =
            serde_json::from_str(r#"{ "usage": { "used": 40, "limit": 100 } }"#).unwrap();
        let usage = to_usage(response);
        assert_eq!(usage.windows[0].used_percent, 40.0);
    }

    #[test]
    fn item_label_wins_over_detail() {
        let response: UsageResponse = serde_json::from_str(
            r#"{ "limits": [
                {
                    "name": "5-hour burst",
                    "detail": { "name": "ignored", "used": "5", "limit": "10" }
                }
            ] }"#,
        )
        .unwrap();
        let usage = to_usage(response);
        assert_eq!(usage.windows[0].label, "5-hour burst");
        assert_eq!(usage.windows[0].used_percent, 50.0);
    }

    #[test]
    fn detail_label_used_when_item_has_none() {
        let response: UsageResponse = serde_json::from_str(
            r#"{ "limits": [
                { "detail": { "title": "Opus window", "used": 1, "limit": 4 } }
            ] }"#,
        )
        .unwrap();
        let usage = to_usage(response);
        assert_eq!(usage.windows[0].label, "Opus window");
        assert_eq!(usage.windows[0].used_percent, 25.0);
    }

    #[test]
    fn used_derives_from_remaining() {
        let response: UsageResponse =
            serde_json::from_str(r#"{ "usage": { "remaining": "25", "limit": "100" } }"#).unwrap();
        let usage = to_usage(response);
        assert_eq!(usage.windows[0].used_percent, 75.0);
    }

    #[test]
    fn minute_and_day_durations_label_and_classify() {
        let response: UsageResponse = serde_json::from_str(
            r#"{ "limits": [
                { "used": 1, "limit": 2, "window": { "duration": 30, "timeUnit": "TIME_UNIT_MINUTE" } },
                { "used": 1, "limit": 2, "window": { "duration": "300", "timeUnit": "TIME_UNIT_MINUTE" } },
                { "used": 1, "limit": 2, "window": { "duration": 7, "timeUnit": "TIME_UNIT_DAY" } }
            ] }"#,
        )
        .unwrap();
        let usage = to_usage(response);
        assert_eq!(usage.windows[0].label, "30m limit");
        assert_eq!(usage.windows[0].kind, WindowKind::Session);
        assert_eq!(usage.windows[1].label, "5h limit");
        assert_eq!(usage.windows[1].kind, WindowKind::Session);
        assert_eq!(usage.windows[2].label, "7d limit");
        assert_eq!(usage.windows[2].kind, WindowKind::Weekly);
    }

    #[test]
    fn reset_in_seconds_becomes_timestamp() {
        let response: UsageResponse =
            serde_json::from_str(r#"{ "usage": { "used": 1, "limit": 4, "resetIn": 3600 } }"#)
                .unwrap();
        let usage = to_usage(response);
        let resets_at = usage.windows[0].resets_at.unwrap();
        let delta = (resets_at - Utc::now()).num_seconds();
        assert!((3500..=3600).contains(&delta));
    }

    #[test]
    fn wallet_without_spending_cap_has_no_limit() {
        let response: UsageResponse = serde_json::from_str(
            r#"{ "boosterWallet": {
                "balance": { "type": "BOOSTER", "amount": "2500000000", "amountLeft": "500000000" },
                "monthlyUsed": { "priceInCents": "250", "currency": "CNY" },
                "monthlyChargeLimitEnabled": false
            } }"#,
        )
        .unwrap();
        let usage = to_usage(response);
        let credits = usage.credits.unwrap();
        assert_eq!(credits.limit, None);
        assert!(!credits.unlimited);
        assert_eq!(credits.used, Some(2.5));
        assert_eq!(credits.remaining, Some(5.0));
    }

    #[test]
    fn non_booster_wallet_is_no_credits() {
        let response: UsageResponse = serde_json::from_str(
            r#"{ "boosterWallet": { "balance": { "type": "GIFT", "amount": 100 } } }"#,
        )
        .unwrap();
        let usage = to_usage(response);
        assert!(usage.credits.is_none());
    }

    #[test]
    fn row_without_limit_is_skipped() {
        let response: UsageResponse =
            serde_json::from_str(r#"{ "usage": { "used": "10" }, "limits": [] }"#).unwrap();
        let usage = to_usage(response);
        assert!(usage.windows.is_empty());
        assert_eq!(usage.min_remaining_percent(), None);
    }
}
