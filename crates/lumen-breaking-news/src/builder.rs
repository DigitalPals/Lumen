use std::{
    sync::{Arc, RwLock},
    time::Duration,
};

use lumen_core::Property;
use tokio_util::sync::CancellationToken;
use tracing::instrument;

use crate::{
    polling::{self, PollingConfig, PollingState},
    service::{BreakingNewsService, BreakingNewsStatus},
    types::Topic,
};

const DEFAULT_POLL_INTERVAL: Duration = Duration::from_secs(5 * 60);
const DEFAULT_MAX_ITEMS: usize = 40;

/// Builder for configuring a [`BreakingNewsService`].
pub struct BreakingNewsServiceBuilder {
    poll_interval: Duration,
    topics: Vec<Topic>,
    language: String,
    country: String,
    notify: bool,
    max_items: usize,
}

impl BreakingNewsServiceBuilder {
    /// Creates a new builder with default configuration.
    ///
    /// Defaults to the World topic with a 5-minute polling interval and
    /// notifications enabled.
    pub fn new() -> Self {
        Self {
            poll_interval: DEFAULT_POLL_INTERVAL,
            topics: vec![Topic::World],
            language: String::from("en-US"),
            country: String::from("US"),
            notify: true,
            max_items: DEFAULT_MAX_ITEMS,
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

    /// Sets the feed language (BCP 47 tag, e.g. `en-US` or `nl`).
    pub fn language(mut self, language: impl Into<String>) -> Self {
        self.language = language.into();
        self
    }

    /// Sets the feed country (ISO 3166-1 alpha-2 code, e.g. `US` or `NL`).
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
            language: self.language.clone(),
            country: self.country.clone(),
            poll_interval: self.poll_interval,
            notify: self.notify,
            max_items: self.max_items,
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
