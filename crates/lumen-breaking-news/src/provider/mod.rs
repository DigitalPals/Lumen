pub(crate) mod google_news;
pub(crate) mod reddit;

pub use reddit::{Subreddit, search_subreddits};

use crate::{
    error::Result,
    types::{NewsItem, Topic},
};

/// Fetches the trend-ranked feed for a topic from the source it belongs
/// to: subreddit topics come from Reddit, everything else from Google
/// News.
///
/// # Errors
///
/// Returns an error when the request fails, the feed answers with a
/// non-success status, or the response is not parseable.
pub async fn fetch_topic(
    client: &reqwest::Client,
    topic: &Topic,
    language: &str,
    country: &str,
) -> Result<Vec<NewsItem>> {
    match topic {
        Topic::Subreddit(name) => reddit::fetch_subreddit(client, name, topic).await,
        _ => google_news::fetch_topic(client, topic, language, country).await,
    }
}
