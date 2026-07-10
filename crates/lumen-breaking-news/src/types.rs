use chrono::{DateTime, Utc};

/// A news topic that can be subscribed to.
///
/// Built-in topics map to Google News section feeds; [`Topic::Custom`]
/// holds a free-form search query and maps to a Google News search feed.
#[derive(Debug, Clone, PartialEq, Eq, Hash)]
pub enum Topic {
    /// World news.
    World,
    /// National/local news for the configured country.
    Local,
    /// Business and finance news.
    Business,
    /// Technology news.
    Technology,
    /// Artificial intelligence news (search feed).
    Ai,
    /// Sports news.
    Sports,
    /// Science news.
    Science,
    /// Health news.
    Health,
    /// Entertainment news.
    Entertainment,
    /// User-defined search query.
    Custom(String),
    /// Subreddit hot listing (Reddit).
    Subreddit(String),
}

impl Topic {
    /// Stable identifier used for deduplication bookkeeping.
    pub fn key(&self) -> String {
        match self {
            Self::World => String::from("world"),
            Self::Local => String::from("local"),
            Self::Business => String::from("business"),
            Self::Technology => String::from("technology"),
            Self::Ai => String::from("ai"),
            Self::Sports => String::from("sports"),
            Self::Science => String::from("science"),
            Self::Health => String::from("health"),
            Self::Entertainment => String::from("entertainment"),
            Self::Custom(query) => format!("custom:{}", query.to_lowercase()),
            Self::Subreddit(name) => format!("reddit:{}", name.to_lowercase()),
        }
    }

    /// Human-readable topic label.
    pub fn label(&self) -> String {
        match self {
            Self::World => String::from("World"),
            Self::Local => String::from("Local"),
            Self::Business => String::from("Business"),
            Self::Technology => String::from("Technology"),
            Self::Ai => String::from("AI"),
            Self::Sports => String::from("Sports"),
            Self::Science => String::from("Science"),
            Self::Health => String::from("Health"),
            Self::Entertainment => String::from("Entertainment"),
            Self::Custom(query) => query.clone(),
            Self::Subreddit(name) => format!("r/{name}"),
        }
    }
}

/// A single headline from a subscribed topic feed.
#[derive(Debug, Clone, PartialEq)]
pub struct NewsItem {
    /// Stable identifier (feed GUID, falls back to the link).
    pub id: String,
    /// Headline text.
    pub title: String,
    /// URL of the article at the news outlet.
    pub link: String,
    /// Name of the news outlet, when the feed provides it.
    pub source: Option<String>,
    /// The subscribed topic this item was fetched for.
    pub topic: Topic,
    /// Publication timestamp, when the feed provides it.
    pub published: Option<DateTime<Utc>>,
}
