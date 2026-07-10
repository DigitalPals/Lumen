use std::{
    collections::{HashMap, HashSet},
    sync::{Arc, Mutex},
    time::Duration,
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
    types::{NewsItem, Topic},
};

const MAX_RETRIES: u32 = 2;
const INITIAL_RETRY_DELAY: Duration = Duration::from_secs(5);
const RATE_LIMIT_DELAY: Duration = Duration::from_secs(60);

/// Only the head of a trend-ranked feed counts as "breaking".
const BREAKING_WINDOW: usize = 10;

/// Ignore stories older than this when deciding whether to notify.
const FRESHNESS: chrono::Duration = chrono::Duration::hours(2);

/// Cap notifications per refresh so a busy news cycle can't flood popups.
const MAX_NOTIFICATIONS_PER_REFRESH: usize = 3;

/// Bookkeeping shared across polling restarts so config changes never
/// re-announce stories that were already seen.
#[derive(Debug, Default)]
pub(crate) struct PollingState {
    /// Item IDs already seen, per topic key. A topic key that is absent
    /// means the topic has never been fetched; its first batch seeds the
    /// set silently instead of notifying.
    seen: Mutex<HashMap<String, HashSet<String>>>,
}

pub(crate) struct PollingConfig {
    pub topics: Vec<Topic>,
    pub language: String,
    pub country: String,
    pub poll_interval: Duration,
    pub notify: bool,
    pub max_items: usize,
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
                    if config.topics.is_empty() {
                        items.set(Vec::new());
                        status.set(BreakingNewsStatus::Loaded);
                        continue;
                    }

                    match refresh(&client, &token, &config).await {
                        Ok(refreshed) => {
                            let fresh = detect_fresh(&state, &refreshed);
                            publish(&items, refreshed, config.max_items);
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

/// Fetches every subscribed topic; fails only when *all* topics fail.
async fn refresh(
    client: &reqwest::Client,
    token: &CancellationToken,
    config: &PollingConfig,
) -> Result<Vec<(Topic, Vec<NewsItem>)>, BreakingNewsErrorKind> {
    let mut results = Vec::new();
    let mut last_error = None;

    for topic in &config.topics {
        match fetch_with_retry(client, token, topic, config).await {
            Ok(items) => results.push((topic.clone(), items)),
            Err(err) => {
                warn!(topic = %topic.label(), error = %error_chain(&err), "cannot fetch news topic");
                last_error = Some(BreakingNewsErrorKind::from(&err));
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

async fn fetch_with_retry(
    client: &reqwest::Client,
    token: &CancellationToken,
    topic: &Topic,
    config: &PollingConfig,
) -> Result<Vec<NewsItem>, Error> {
    let mut attempt = 1;
    loop {
        match provider::fetch_topic(client, topic, &config.language, &config.country).await {
            Ok(items) => return Ok(items),
            Err(err) if err.is_retryable() && attempt < MAX_RETRIES => {
                let delay = if matches!(err, Error::RateLimited { .. }) {
                    RATE_LIMIT_DELAY
                } else {
                    INITIAL_RETRY_DELAY * 2u32.saturating_pow(attempt - 1)
                };
                debug!(
                    topic = %topic.label(),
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

/// Returns unseen, recent stories from the head of each topic feed and
/// records everything fetched as seen.
fn detect_fresh(state: &Arc<PollingState>, refreshed: &[(Topic, Vec<NewsItem>)]) -> Vec<NewsItem> {
    let Ok(mut seen) = state.seen.lock() else {
        return Vec::new();
    };

    let now = Utc::now();
    let mut fresh = Vec::new();

    for (topic, items) in refreshed {
        let topic_key = topic.key();
        let fetched_ids: HashSet<String> = items.iter().map(|item| item.id.clone()).collect();

        match seen.get_mut(&topic_key) {
            None => {
                // First fetch for this topic: seed silently.
                seen.insert(topic_key, fetched_ids);
            }
            Some(topic_seen) => {
                for item in items.iter().take(BREAKING_WINDOW) {
                    let recent = item
                        .published
                        .is_none_or(|published| now - published < FRESHNESS);
                    if recent && !topic_seen.contains(&item.id) {
                        fresh.push(item.clone());
                    }
                }

                topic_seen.extend(fetched_ids.iter().cloned());
                // Bound memory: once the set grows well past feed size,
                // keep only IDs still present in the current fetch.
                if topic_seen.len() > 500 {
                    topic_seen.retain(|id| fetched_ids.contains(id));
                }
            }
        }
    }

    fresh
}

fn publish(items: &Property<Vec<Arc<NewsItem>>>, refreshed: Vec<(Topic, Vec<NewsItem>)>, max_items: usize) {
    let mut merged: Vec<Arc<NewsItem>> = Vec::new();
    let mut seen_links = HashSet::new();

    for (_, topic_items) in refreshed {
        for item in topic_items {
            if seen_links.insert(item.link.clone()) {
                merged.push(Arc::new(item));
            }
        }
    }

    merged.sort_by(|a, b| b.published.cmp(&a.published));
    merged.truncate(max_items);

    debug!(count = merged.len(), "breaking news updated");
    items.set(merged);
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
