//! Breaking news service polling followed subreddit feeds.
//!
//! Fetches ranked listings (hot, rising, top, new) from Reddit's open
//! Atom feeds for a configurable set of subreddit subscriptions, exposes
//! the breaking head of each listing as a reactive
//! [`Property`](lumen_core::Property), and raises a desktop notification
//! (via `org.freedesktop.Notifications`) when a fresh story enters a
//! followed feed.
//!
//! # Quick Start
//!
//! ```rust,no_run
//! use lumen_breaking_news::{BreakingNewsService, Feed, SortMode};
//!
//! let news = BreakingNewsService::builder()
//!     .feeds(vec![
//!         Feed::new("worldnews", SortMode::Rising),
//!         Feed::new("technology", SortMode::Hot),
//!     ])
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

mod notify;
pub(crate) mod polling;

/// Feed provider implementations.
pub mod provider;

mod service;

/// News item and feed types.
pub mod types;

pub use builder::BreakingNewsServiceBuilder;
pub use error::{Error, Result};
pub use provider::{Subreddit, search_subreddits};
pub use service::{BreakingNewsErrorKind, BreakingNewsService, BreakingNewsStatus};
pub use types::{Feed, NewsItem, SortMode};
