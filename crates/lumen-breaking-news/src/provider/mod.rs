pub(crate) mod reddit;

pub(crate) use reddit::{FetchedFeed, RateLimit, sanitize_subreddit};
pub use reddit::{Subreddit, search_subreddits};

use crate::{error::Result, types::SortMode};

/// Fetches one ranked listing covering the given subreddits in a single
/// request; headlines come back attributed to their own subreddit.
///
/// # Errors
///
/// Returns an error when the request fails, the feed answers with a
/// non-success status, or the response is not parseable.
pub async fn fetch_feed(
    client: &reqwest::Client,
    subreddits: &[String],
    sort: SortMode,
) -> Result<FetchedFeed> {
    reddit::fetch_subreddits(client, subreddits, sort).await
}
