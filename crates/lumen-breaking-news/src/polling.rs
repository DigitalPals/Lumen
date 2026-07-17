use std::{
    collections::{HashMap, HashSet},
    sync::{Arc, Mutex},
    time::{Duration, Instant},
};

use chrono::Utc;
use lumen_core::Property;
use tokio::time::{interval, sleep};
use tokio_util::sync::CancellationToken;
use tracing::{debug, warn};

use crate::{
    error::{Error, error_chain},
    notify, provider,
    service::{BreakingNewsErrorKind, BreakingNewsStatus},
    types::{Feed, NewsItem},
};

const MAX_RETRIES: u32 = 2;
const INITIAL_RETRY_DELAY: Duration = Duration::from_secs(5);

/// Pause between feed requests within one refresh; a burst of
/// back-to-back requests is what trips Reddit's per-IP rate limit.
const FEED_SPACING: Duration = Duration::from_secs(2);

/// Network pause after a 429 without a Retry-After header.
const DEFAULT_COOLDOWN: Duration = Duration::from_secs(90);

/// A cached response still this close to the poll interval counts as
/// stale, so the regular tick refetches instead of serving cache.
const CACHE_MARGIN: Duration = Duration::from_secs(10);

/// Ignore stories older than this when deciding whether to notify.
const FRESHNESS: chrono::Duration = chrono::Duration::hours(2);

/// Cap notifications per refresh so a busy news cycle can't flood popups.
const MAX_NOTIFICATIONS_PER_REFRESH: usize = 3;

/// Bookkeeping shared across polling restarts so config changes never
/// re-announce stories that were already seen, and never refetch
/// responses that are still fresh.
#[derive(Debug, Default)]
pub(crate) struct PollingState {
    /// Item IDs already seen, per feed key. A feed key that is absent
    /// means the feed has never been fetched; its first batch seeds the
    /// set silently instead of notifying.
    seen: Mutex<HashMap<String, HashSet<String>>>,
    /// Links dismissed via the dropdown's clear button; they stay hidden
    /// until they naturally leave the feeds.
    pub(crate) dismissed: Mutex<HashSet<String>>,
    /// Raw (unfiltered) fetch results per feed key. Settings changes
    /// restart polling; serving restarts from this cache keeps them free
    /// of network traffic.
    cache: Mutex<HashMap<String, CachedFetch>>,
    /// After a 429, no request goes out until this instant; stale cache
    /// is served instead.
    cooldown_until: Mutex<Option<Instant>>,
}

#[derive(Debug)]
struct CachedFetch {
    fetched_at: Instant,
    items: Vec<NewsItem>,
}

impl PollingState {
    /// Returns the cached response for a feed when younger than `max_age`.
    fn cached(&self, key: &str, max_age: Duration) -> Option<Vec<NewsItem>> {
        let cache = self.cache.lock().ok()?;
        let entry = cache.get(key)?;
        (entry.fetched_at.elapsed() < max_age).then(|| entry.items.clone())
    }

    /// Returns the cached response for a feed regardless of age.
    fn cached_stale(&self, key: &str) -> Option<Vec<NewsItem>> {
        let cache = self.cache.lock().ok()?;
        cache.get(key).map(|entry| entry.items.clone())
    }

    fn store(&self, key: String, items: Vec<NewsItem>) {
        if let Ok(mut cache) = self.cache.lock() {
            cache.insert(
                key,
                CachedFetch {
                    fetched_at: Instant::now(),
                    items,
                },
            );
        }
    }

    /// Drops cache entries for feeds that are no longer followed.
    fn prune_cache(&self, live_keys: &HashSet<String>) {
        if let Ok(mut cache) = self.cache.lock() {
            cache.retain(|key, _| live_keys.contains(key));
        }
    }

    fn cooldown_active(&self) -> bool {
        self.cooldown_until
            .lock()
            .ok()
            .and_then(|guard| *guard)
            .is_some_and(|until| Instant::now() < until)
    }

    fn start_cooldown(&self, duration: Duration) {
        if let Ok(mut guard) = self.cooldown_until.lock() {
            *guard = Some(Instant::now() + duration);
        }
    }
}

pub(crate) struct PollingConfig {
    pub feeds: Vec<Feed>,
    pub poll_interval: Duration,
    pub notify: bool,
    pub max_items: usize,
    /// Hide stories older than this many hours; 0 disables the age filter.
    pub max_age_hours: u32,
}

pub(crate) fn spawn(
    token: CancellationToken,
    items: Property<Vec<Arc<NewsItem>>>,
    unread: Property<u32>,
    status: Property<BreakingNewsStatus>,
    state: Arc<PollingState>,
    config: PollingConfig,
) {
    tokio::spawn(async move {
        let client = reqwest::Client::new();
        let connection = zbus::Connection::session().await.ok();
        if connection.is_none() {
            warn!("session bus unavailable, breaking news notifications disabled");
        }

        let mut ticker = interval(config.poll_interval);

        loop {
            tokio::select! {
                () = token.cancelled() => {
                    debug!("breaking news polling stopped");
                    return;
                }
                _ = ticker.tick() => {
                    if config.feeds.is_empty() {
                        items.set(Vec::new());
                        status.set(BreakingNewsStatus::Loaded);
                        continue;
                    }

                    match refresh(&client, &token, &config, &state).await {
                        Ok(refreshed) => {
                            let fresh = detect_fresh(&state, &refreshed);
                            publish(&items, &state, refreshed, config.max_items, config.max_age_hours);
                            status.set(BreakingNewsStatus::Loaded);

                            if !fresh.is_empty() {
                                unread.set(unread.get().saturating_add(fresh.len() as u32));
                                if config.notify && let Some(connection) = &connection {
                                    announce(connection, &fresh).await;
                                }
                            }
                        }
                        Err(kind) => status.set(BreakingNewsStatus::Error(kind)),
                    }
                }
            }
        }
    });
}

/// Fetches every followed feed and applies its keyword filters; fails
/// only when *all* feeds come up empty-handed.
///
/// Cache-first: responses younger than the poll interval are reused
/// without touching the network, which makes the polling restarts
/// triggered by settings changes free. A 429 puts all network traffic
/// on a cooldown and serves stale cache instead of retrying.
async fn refresh(
    client: &reqwest::Client,
    token: &CancellationToken,
    config: &PollingConfig,
    state: &Arc<PollingState>,
) -> Result<Vec<(Feed, Vec<NewsItem>)>, BreakingNewsErrorKind> {
    let live_keys: HashSet<String> = config.feeds.iter().map(Feed::key).collect();
    state.prune_cache(&live_keys);

    let freshness = config.poll_interval.saturating_sub(CACHE_MARGIN);
    let mut results = Vec::new();
    let mut last_error = None;
    let mut requested = false;

    for feed in &config.feeds {
        let key = feed.key();

        if let Some(items) = state.cached(&key, freshness) {
            results.push((feed.clone(), admit(feed, items)));
            continue;
        }

        // During a rate-limit cooldown, stale headlines beat another 429.
        if state.cooldown_active() {
            last_error = Some(BreakingNewsErrorKind::RateLimited);
            if let Some(items) = state.cached_stale(&key) {
                results.push((feed.clone(), admit(feed, items)));
            }
            continue;
        }

        if requested {
            tokio::select! {
                () = token.cancelled() => break,
                () = sleep(FEED_SPACING) => {}
            }
        }
        requested = true;

        match fetch_with_retry(client, token, feed).await {
            Ok(items) => {
                state.store(key, items.clone());
                results.push((feed.clone(), admit(feed, items)));
            }
            Err(err) => {
                if let Error::RateLimited { retry_after, .. } = &err {
                    state.start_cooldown(retry_after.unwrap_or(DEFAULT_COOLDOWN));
                }
                warn!(feed = %feed.label(), error = %error_chain(&err), "cannot fetch news feed");
                last_error = Some(BreakingNewsErrorKind::from(&err));
                if let Some(items) = state.cached_stale(&key) {
                    results.push((feed.clone(), admit(feed, items)));
                }
            }
        }
    }

    if results.is_empty()
        && let Some(kind) = last_error
    {
        return Err(kind);
    }

    Ok(results)
}

/// Applies a feed's keyword filters to raw fetch results.
fn admit(feed: &Feed, items: Vec<NewsItem>) -> Vec<NewsItem> {
    items
        .into_iter()
        .filter(|item| feed.admits(&item.title))
        .collect()
}

async fn fetch_with_retry(
    client: &reqwest::Client,
    token: &CancellationToken,
    feed: &Feed,
) -> Result<Vec<NewsItem>, Error> {
    let mut attempt = 1;
    loop {
        match provider::fetch_feed(client, feed).await {
            Ok(items) => return Ok(items),
            Err(err) if err.is_retryable() && attempt < MAX_RETRIES => {
                let delay = INITIAL_RETRY_DELAY * 2u32.saturating_pow(attempt - 1);
                debug!(
                    feed = %feed.label(),
                    error = %error_chain(&err),
                    attempt,
                    delay_ms = delay.as_millis(),
                    "news fetch failed, retrying"
                );
                tokio::select! {
                    () = token.cancelled() => return Err(err),
                    () = sleep(delay) => {}
                }
                attempt += 1;
            }
            Err(err) => return Err(err),
        }
    }
}

/// Returns unseen, recent stories from the breaking window of each feed
/// and records everything fetched as seen.
fn detect_fresh(state: &Arc<PollingState>, refreshed: &[(Feed, Vec<NewsItem>)]) -> Vec<NewsItem> {
    let Ok(mut seen) = state.seen.lock() else {
        return Vec::new();
    };

    let now = Utc::now();
    let mut fresh = Vec::new();

    for (feed, items) in refreshed {
        let feed_key = feed.key();
        let fetched_ids: HashSet<String> = items.iter().map(|item| item.id.clone()).collect();

        match seen.get_mut(&feed_key) {
            None => {
                // First fetch for this feed: seed silently.
                seen.insert(feed_key, fetched_ids);
            }
            Some(feed_seen) => {
                for item in items.iter().take(feed.sort.breaking_window()) {
                    let recent = item
                        .published
                        .is_none_or(|published| now - published < FRESHNESS);
                    if recent && !feed_seen.contains(&item.id) {
                        fresh.push(item.clone());
                    }
                }

                feed_seen.extend(fetched_ids.iter().cloned());
                // Bound memory: once the set grows well past feed size,
                // keep only IDs still present in the current fetch.
                if feed_seen.len() > 500 {
                    feed_seen.retain(|id| fetched_ids.contains(id));
                }
            }
        }
    }

    fresh
}

fn publish(
    items: &Property<Vec<Arc<NewsItem>>>,
    state: &Arc<PollingState>,
    refreshed: Vec<(Feed, Vec<NewsItem>)>,
    max_items: usize,
    max_age_hours: u32,
) {
    let merged = if let Ok(mut dismissed) = state.dismissed.lock() {
        // Dismissed stories that left every feed can never reappear;
        // dropping them keeps the set bounded.
        let fetched: HashSet<&str> = refreshed
            .iter()
            .flat_map(|(_, feed_items)| feed_items.iter().map(|item| item.link.as_str()))
            .collect();
        dismissed.retain(|link| fetched.contains(link.as_str()));

        select_breaking(refreshed, &dismissed, max_items, max_age_hours, Utc::now())
    } else {
        select_breaking(
            refreshed,
            &HashSet::new(),
            max_items,
            max_age_hours,
            Utc::now(),
        )
    };

    debug!(count = merged.len(), "breaking news updated");
    items.set(merged);
}

/// Reduces raw feed results to what counts as breaking: only the head of
/// each ranked listing (sized per sort mode), only recent stories not
/// dismissed by the user, deduplicated across feeds and sorted newest
/// first.
fn select_breaking(
    refreshed: Vec<(Feed, Vec<NewsItem>)>,
    dismissed: &HashSet<String>,
    max_items: usize,
    max_age_hours: u32,
    now: chrono::DateTime<Utc>,
) -> Vec<Arc<NewsItem>> {
    let cutoff = (max_age_hours > 0).then(|| chrono::Duration::hours(i64::from(max_age_hours)));

    let mut merged: Vec<Arc<NewsItem>> = Vec::new();
    let mut seen_links = HashSet::new();

    for (feed, feed_items) in refreshed {
        for item in feed_items.into_iter().take(feed.sort.breaking_window()) {
            let recent = cutoff.is_none_or(|cutoff| {
                item.published
                    .is_none_or(|published| now - published < cutoff)
            });
            if recent && !dismissed.contains(&item.link) && seen_links.insert(item.link.clone()) {
                merged.push(Arc::new(item));
            }
        }
    }

    merged.sort_by_key(|item| std::cmp::Reverse(item.published));
    merged.truncate(max_items);
    merged
}

async fn announce(connection: &zbus::Connection, fresh: &[NewsItem]) {
    for item in fresh.iter().take(MAX_NOTIFICATIONS_PER_REFRESH) {
        if let Err(err) = notify::send(connection, item).await {
            warn!(error = %err, "cannot send breaking news notification");
        }
    }

    let skipped = fresh.len().saturating_sub(MAX_NOTIFICATIONS_PER_REFRESH);
    if skipped > 0 {
        debug!(skipped, "suppressed additional breaking news notifications");
    }
}

impl From<&Error> for BreakingNewsErrorKind {
    fn from(err: &Error) -> Self {
        match err {
            Error::Http { .. } => Self::Network,
            Error::RateLimited { .. } => Self::RateLimited,
            Error::ProviderStatus { .. } | Error::Parse { .. } => Self::Other,
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::types::SortMode;

    fn item(link: &str, minutes_old: i64, now: chrono::DateTime<Utc>) -> NewsItem {
        NewsItem {
            id: link.to_owned(),
            title: link.to_owned(),
            link: link.to_owned(),
            comments: link.to_owned(),
            source: None,
            subreddit: String::from("worldnews"),
            published: Some(now - chrono::Duration::minutes(minutes_old)),
            excerpt: None,
        }
    }

    fn feed(sort: SortMode) -> Feed {
        Feed::new("worldnews", sort)
    }

    #[test]
    fn select_breaking_keeps_only_feed_head_and_recent() {
        let now = Utc::now();
        let mut listing: Vec<NewsItem> = (0..40)
            .map(|i| item(&format!("https://a/{i}"), i, now))
            .collect();
        // Deep in the feed but brand new: outside the breaking window.
        listing.push(item("https://a/deep", 0, now));
        // Head of the feed but stale: outside the age window.
        listing[1] = item("https://a/stale", 60 * 13, now);

        let selected = select_breaking(
            vec![(feed(SortMode::Hot), listing)],
            &HashSet::new(),
            40,
            12,
            now,
        );

        assert_eq!(selected.len(), SortMode::Hot.breaking_window() - 1);
        assert!(!selected.iter().any(|i| i.link == "https://a/deep"));
        assert!(!selected.iter().any(|i| i.link == "https://a/stale"));
    }

    #[test]
    fn select_breaking_window_depends_on_sort() {
        let now = Utc::now();
        let listing: Vec<NewsItem> = (0..25)
            .map(|i| item(&format!("https://a/{i}"), i, now))
            .collect();

        let rising = select_breaking(
            vec![(feed(SortMode::Rising), listing.clone())],
            &HashSet::new(),
            40,
            12,
            now,
        );
        assert_eq!(rising.len(), 25);

        let hot = select_breaking(
            vec![(feed(SortMode::Hot), listing)],
            &HashSet::new(),
            40,
            12,
            now,
        );
        assert_eq!(hot.len(), SortMode::Hot.breaking_window());
    }

    #[test]
    fn select_breaking_zero_age_disables_filter() {
        let now = Utc::now();
        let listing = vec![item("https://a/old", 60 * 100, now)];
        let selected = select_breaking(
            vec![(feed(SortMode::Hot), listing)],
            &HashSet::new(),
            40,
            0,
            now,
        );
        assert_eq!(selected.len(), 1);
    }

    #[test]
    fn select_breaking_dedups_across_feeds() {
        let now = Utc::now();
        let feed_a = vec![item("https://same", 1, now)];
        let feed_b = vec![item("https://same", 1, now)];
        let selected = select_breaking(
            vec![
                (Feed::new("worldnews", SortMode::Hot), feed_a),
                (Feed::new("news", SortMode::Rising), feed_b),
            ],
            &HashSet::new(),
            40,
            12,
            now,
        );
        assert_eq!(selected.len(), 1);
    }

    #[test]
    fn cache_serves_fresh_and_reports_stale() {
        let state = PollingState::default();
        assert!(state.cached("k", Duration::from_secs(60)).is_none());

        state.store(String::from("k"), Vec::new());
        assert!(state.cached("k", Duration::from_secs(60)).is_some());
        assert!(state.cached("k", Duration::ZERO).is_none());
        assert!(state.cached_stale("k").is_some());

        state.prune_cache(&HashSet::new());
        assert!(state.cached_stale("k").is_none());
    }

    #[test]
    fn cooldown_expires() {
        let state = PollingState::default();
        assert!(!state.cooldown_active());

        state.start_cooldown(Duration::from_secs(60));
        assert!(state.cooldown_active());

        state.start_cooldown(Duration::ZERO);
        assert!(!state.cooldown_active());
    }

    #[test]
    fn admit_applies_feed_filters() {
        let now = Utc::now();
        let mut feed = Feed::new("worldnews", SortMode::Hot);
        feed.exclude = vec![String::from("kept")];

        let admitted = admit(&feed, vec![item("https://a/kept", 1, now)]);
        assert!(admitted.is_empty());
    }

    #[test]
    fn select_breaking_hides_dismissed_links() {
        let now = Utc::now();
        let listing = vec![
            item("https://a/kept", 1, now),
            item("https://a/cleared", 1, now),
        ];
        let dismissed = HashSet::from([String::from("https://a/cleared")]);
        let selected = select_breaking(
            vec![(feed(SortMode::Hot), listing)],
            &dismissed,
            40,
            12,
            now,
        );
        assert_eq!(selected.len(), 1);
        assert_eq!(selected[0].link, "https://a/kept");
    }
}
