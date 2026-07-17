pub(crate) mod reddit;

pub use reddit::{Subreddit, search_subreddits};

use crate::{
    error::Result,
    types::{Feed, NewsItem},
};

/// Fetches the configured ranked listing for a feed's subreddit.
///
/// # Errors
///
/// Returns an error when the request fails, the feed answers with a
/// non-success status, or the response is not parseable.
pub async fn fetch_feed(client: &reqwest::Client, feed: &Feed) -> Result<Vec<NewsItem>> {
    reddit::fetch_subreddit(client, &feed.subreddit, feed.sort).await
}
