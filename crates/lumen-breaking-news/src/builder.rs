use std::{
    sync::{Arc, RwLock},
    time::Duration,
};

use lumen_core::Property;
use tokio_util::sync::CancellationToken;
use tracing::instrument;

use crate::{
    locale,
    polling::{self, PollingConfig, PollingState},
    service::{BreakingNewsService, BreakingNewsStatus},
    types::Topic,
};

const DEFAULT_POLL_INTERVAL: Duration = Duration::from_secs(5 * 60);
const DEFAULT_MAX_ITEMS: usize = 40;
const DEFAULT_MAX_AGE_HOURS: u32 = 12;

/// Builder for configuring a [`BreakingNewsService`].
pub struct BreakingNewsServiceBuilder {
    poll_interval: Duration,
    topics: Vec<Topic>,
    language: String,
    country: String,
    notify: bool,
    max_items: usize,
    max_age_hours: u32,
}

impl BreakingNewsServiceBuilder {
    /// Creates a new builder with default configuration.
    ///
    /// Defaults to the World topic with a 5-minute polling interval,
    /// notifications enabled, and locale auto-detection.
    pub fn new() -> Self {
        Self {
            poll_interval: DEFAULT_POLL_INTERVAL,
            topics: vec![Topic::World],
            language: String::from(locale::AUTO),
            country: String::from(locale::AUTO),
            notify: true,
            max_items: DEFAULT_MAX_ITEMS,
            max_age_hours: DEFAULT_MAX_AGE_HOURS,
        }
    }

    /// Sets the topic subscriptions.
    pub fn topics(mut self, topics: Vec<Topic>) -> Self {
        self.topics = topics;
        self
    }

    /// Sets the polling interval for feed refreshes.
    pub fn poll_interval(mut self, interval: Duration) -> Self {
        self.poll_interval = interval;
        self
    }

    /// Sets the feed language (BCP 47 tag, e.g. `en-US` or `nl`), or
    /// `auto` to detect from the POSIX locale environment.
    pub fn language(mut self, language: impl Into<String>) -> Self {
        self.language = language.into();
        self
    }

    /// Sets the feed country (ISO 3166-1 alpha-2 code, e.g. `US` or `NL`),
    /// or `auto` to detect from the POSIX locale environment.
    pub fn country(mut self, country: impl Into<String>) -> Self {
        self.country = country.into();
        self
    }

    /// Enables or disables desktop notifications for fresh stories.
    pub fn notify(mut self, notify: bool) -> Self {
        self.notify = notify;
        self
    }

    /// Caps how many headlines are kept for the dropdown.
    pub fn max_items(mut self, max_items: usize) -> Self {
        self.max_items = max_items;
        self
    }

    /// Hides stories older than this many hours; 0 disables the age filter.
    pub fn max_age_hours(mut self, max_age_hours: u32) -> Self {
        self.max_age_hours = max_age_hours;
        self
    }

    /// Builds the service and starts the background polling task.
    #[instrument(skip_all, name = "BreakingNewsService::build")]
    pub fn build(self) -> BreakingNewsService {
        let cancellation_token = CancellationToken::new();
        let items = Property::new(Vec::new());
        let unread = Property::new(0);
        let status = Property::new(BreakingNewsStatus::Loading);
        let state = Arc::new(PollingState::default());

        let config = PollingConfig {
            topics: self.topics.clone(),
            language: locale::resolve_language(&self.language),
            country: locale::resolve_country(&self.country),
            poll_interval: self.poll_interval,
            notify: self.notify,
            max_items: self.max_items,
            max_age_hours: self.max_age_hours,
        };

        let polling_token = cancellation_token.child_token();
        polling::spawn(
            polling_token.clone(),
            items.clone(),
            unread.clone(),
            status.clone(),
            state.clone(),
            config,
        );

        BreakingNewsService {
            cancellation_token,
            polling_token: RwLock::new(polling_token),
            poll_interval: RwLock::new(self.poll_interval),
            topics: RwLock::new(self.topics),
            language: RwLock::new(self.language),
            country: RwLock::new(self.country),
            notify: RwLock::new(self.notify),
            max_items: RwLock::new(self.max_items),
            max_age_hours: RwLock::new(self.max_age_hours),
            state,
            items,
            unread,
            status,
        }
    }
}

impl Default for BreakingNewsServiceBuilder {
    fn default() -> Self {
        Self::new()
    }
}
