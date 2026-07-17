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
    types::{Feed, SortMode},
};

const DEFAULT_POLL_INTERVAL: Duration = Duration::from_secs(5 * 60);
const DEFAULT_MAX_ITEMS: usize = 40;
const DEFAULT_MAX_AGE_HOURS: u32 = 6;

/// Builder for configuring a [`BreakingNewsService`].
pub struct BreakingNewsServiceBuilder {
    poll_interval: Duration,
    feeds: Vec<Feed>,
    notify: bool,
    max_items: usize,
    max_age_hours: u32,
}

impl BreakingNewsServiceBuilder {
    /// Creates a new builder with default configuration.
    ///
    /// Defaults to r/worldnews on the Rising listing with a 5-minute
    /// polling interval and notifications enabled.
    pub fn new() -> Self {
        Self {
            poll_interval: DEFAULT_POLL_INTERVAL,
            feeds: vec![Feed::new("worldnews", SortMode::Rising)],
            notify: true,
            max_items: DEFAULT_MAX_ITEMS,
            max_age_hours: DEFAULT_MAX_AGE_HOURS,
        }
    }

    /// Sets the followed subreddit feeds.
    pub fn feeds(mut self, feeds: Vec<Feed>) -> Self {
        self.feeds = feeds;
        self
    }

    /// Sets the polling interval for feed refreshes.
    pub fn poll_interval(mut self, interval: Duration) -> Self {
        self.poll_interval = interval;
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
            feeds: self.feeds.clone(),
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
            feeds: RwLock::new(self.feeds),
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
