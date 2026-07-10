use std::{
    sync::{Arc, RwLock},
    time::Duration,
};

use lumen_core::Property;
use tokio_util::sync::CancellationToken;
use tracing::debug;

use crate::{
    builder::BreakingNewsServiceBuilder,
    locale,
    polling::{self, PollingConfig, PollingState},
    types::{NewsItem, Topic},
};

/// Categorized error for UI display without implementation details.
#[derive(Debug, Clone, PartialEq)]
pub enum BreakingNewsErrorKind {
    /// Network-level failure (DNS, timeout, connection refused).
    Network,
    /// Feed rate limit exceeded.
    RateLimited,
    /// Anything else (parse errors, unexpected status codes, etc.).
    Other,
}

/// Fetch lifecycle state exposed to UI consumers.
#[derive(Debug, Clone, PartialEq)]
pub enum BreakingNewsStatus {
    /// Initial state or refresh in progress.
    Loading,
    /// At least one successful fetch has completed.
    Loaded,
    /// All topics failed to fetch.
    Error(BreakingNewsErrorKind),
}

/// Breaking news service polling subscribed topic feeds.
///
/// Provides reactive access to trending headlines through
/// `Property<Vec<Arc<NewsItem>>>`, tracks an unread counter for the bar
/// button badge, and raises desktop notifications for fresh stories.
///
/// All configuration can be changed at runtime via setter methods:
/// - [`set_topics`](Self::set_topics) - Change topic subscriptions
/// - [`set_poll_interval`](Self::set_poll_interval) - Change polling frequency
/// - [`set_locale`](Self::set_locale) - Change feed language/country
/// - [`set_notify`](Self::set_notify) - Toggle desktop notifications
/// - [`set_max_items`](Self::set_max_items) - Cap headlines kept for the dropdown
#[derive(Debug)]
pub struct BreakingNewsService {
    pub(crate) cancellation_token: CancellationToken,
    pub(crate) polling_token: RwLock<CancellationToken>,
    pub(crate) poll_interval: RwLock<Duration>,
    pub(crate) topics: RwLock<Vec<Topic>>,
    pub(crate) language: RwLock<String>,
    pub(crate) country: RwLock<String>,
    pub(crate) notify: RwLock<bool>,
    pub(crate) max_items: RwLock<usize>,
    pub(crate) max_age_hours: RwLock<u32>,
    pub(crate) state: Arc<PollingState>,

    /// Latest headlines across subscribed topics, newest first.
    pub items: Property<Vec<Arc<NewsItem>>>,

    /// Headlines discovered since the last [`mark_read`](Self::mark_read).
    pub unread: Property<u32>,

    /// Current fetch lifecycle state.
    pub status: Property<BreakingNewsStatus>,
}

impl BreakingNewsService {
    /// Returns a builder for configuring the breaking news service.
    pub fn builder() -> BreakingNewsServiceBuilder {
        BreakingNewsServiceBuilder::new()
    }

    /// Replaces the topic subscriptions.
    pub fn set_topics(&self, topics: Vec<Topic>) {
        debug!(?topics, "Updating breaking news topics");
        if let Ok(mut guard) = self.topics.write() {
            *guard = topics;
        }
        self.restart_polling();
    }

    /// Updates the polling interval.
    pub fn set_poll_interval(&self, interval: Duration) {
        debug!(?interval, "Updating breaking news polling interval");
        if let Ok(mut guard) = self.poll_interval.write() {
            *guard = interval;
        }
        self.restart_polling();
    }

    /// Updates the feed language (BCP 47 tag) and country (ISO 3166-1
    /// alpha-2 code). Either value may be `"auto"` to detect from the
    /// POSIX locale environment.
    pub fn set_locale(&self, language: String, country: String) {
        debug!(%language, %country, "Updating breaking news locale");
        if let Ok(mut guard) = self.language.write() {
            *guard = language;
        }
        if let Ok(mut guard) = self.country.write() {
            *guard = country;
        }
        self.restart_polling();
    }

    /// Toggles desktop notifications for fresh stories.
    pub fn set_notify(&self, notify: bool) {
        debug!(notify, "Updating breaking news notification toggle");
        if let Ok(mut guard) = self.notify.write() {
            *guard = notify;
        }
        self.restart_polling();
    }

    /// Caps how many headlines are kept for the dropdown.
    pub fn set_max_items(&self, max_items: usize) {
        debug!(max_items, "Updating breaking news item cap");
        if let Ok(mut guard) = self.max_items.write() {
            *guard = max_items;
        }
        self.restart_polling();
    }

    /// Hides stories older than this many hours; 0 disables the age filter.
    pub fn set_max_age_hours(&self, max_age_hours: u32) {
        debug!(max_age_hours, "Updating breaking news age filter");
        if let Ok(mut guard) = self.max_age_hours.write() {
            *guard = max_age_hours;
        }
        self.restart_polling();
    }

    /// Resets the unread counter (e.g. when the dropdown is opened).
    pub fn mark_read(&self) {
        if self.unread.get() != 0 {
            self.unread.set(0);
        }
    }

    /// Dismisses all current headlines: empties the list and keeps the
    /// dismissed stories hidden on subsequent refreshes until they leave
    /// the feeds. Genuinely new stories still come through.
    pub fn clear(&self) {
        let current = self.items.get();
        if let Ok(mut dismissed) = self.state.dismissed.lock() {
            dismissed.extend(current.iter().map(|item| item.link.clone()));
        }
        self.items.set(Vec::new());
        self.mark_read();
    }

    fn restart_polling(&self) {
        self.status.set(BreakingNewsStatus::Loading);

        let config = PollingConfig {
            topics: self
                .topics
                .read()
                .map(|guard| guard.clone())
                .unwrap_or_default(),
            language: locale::resolve_language(
                &self
                    .language
                    .read()
                    .map(|guard| guard.clone())
                    .unwrap_or_else(|_| String::from(locale::AUTO)),
            ),
            country: locale::resolve_country(
                &self
                    .country
                    .read()
                    .map(|guard| guard.clone())
                    .unwrap_or_else(|_| String::from(locale::AUTO)),
            ),
            poll_interval: self
                .poll_interval
                .read()
                .map(|guard| *guard)
                .unwrap_or(Duration::from_secs(300)),
            notify: self.notify.read().map(|guard| *guard).unwrap_or(true),
            max_items: self.max_items.read().map(|guard| *guard).unwrap_or(40),
            max_age_hours: self.max_age_hours.read().map(|guard| *guard).unwrap_or(12),
        };

        let new_token = self.cancellation_token.child_token();
        if let Ok(mut guard) = self.polling_token.write() {
            guard.cancel();
            polling::spawn(
                new_token.clone(),
                self.items.clone(),
                self.unread.clone(),
                self.status.clone(),
                self.state.clone(),
                config,
            );
            *guard = new_token;
        }
    }
}

impl Drop for BreakingNewsService {
    fn drop(&mut self) {
        self.cancellation_token.cancel();
    }
}
