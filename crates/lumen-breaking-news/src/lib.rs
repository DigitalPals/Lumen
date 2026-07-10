//! Breaking news service polling trending headlines per topic.
//!
//! Fetches trend-ranked headlines from Google News RSS topic feeds for a
//! configurable set of topic subscriptions, exposes them as a reactive
//! [`Property`](lumen_core::Property), and raises a desktop notification
//! (via `org.freedesktop.Notifications`) when a fresh story enters the top
//! of a subscribed feed.
//!
//! # Quick Start
//!
//! ```rust,no_run
//! use lumen_breaking_news::{BreakingNewsService, Topic};
//!
//! let news = BreakingNewsService::builder()
//!     .topics(vec![Topic::World, Topic::Technology])
//!     .build();
//!
//! for item in news.items.get() {
//!     println!("{} ({})", item.title, item.link);
//! }
//! ```
//!
//! # Reactive Properties
//!
//! | Field | Type | Description |
//! |-------|------|-------------|
//! | `items` | `Vec<Arc<NewsItem>>` | Latest headlines, newest first |
//! | `unread` | `u32` | Headlines discovered since [`mark_read`](BreakingNewsService::mark_read) |
//! | `status` | [`BreakingNewsStatus`] | Fetch lifecycle state |
//!
//! # Runtime Updates
//!
//! All settings can change after creation via the `set_*` methods on
//! [`BreakingNewsService`]; each restarts the polling loop with the new
//! configuration while keeping already-seen stories deduplicated.

mod builder;

/// Breaking news error types and result aliases.
pub mod error;

mod locale;
mod notify;
pub(crate) mod polling;

/// Feed provider implementations.
pub mod provider;

mod service;

/// News item and topic types.
pub mod types;

pub use builder::BreakingNewsServiceBuilder;
pub use error::{Error, Result};
pub use provider::{Subreddit, search_subreddits};
pub use service::{BreakingNewsErrorKind, BreakingNewsService, BreakingNewsStatus};
pub use types::{NewsItem, Topic};
