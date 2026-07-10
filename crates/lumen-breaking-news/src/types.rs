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
        }
    }

    /// Human-readable topic label.
    pub fn label(&self) -> &str {
        match self {
            Self::World => "World",
            Self::Local => "Local",
            Self::Business => "Business",
            Self::Technology => "Technology",
            Self::Ai => "AI",
            Self::Sports => "Sports",
            Self::Science => "Science",
            Self::Health => "Health",
            Self::Entertainment => "Entertainment",
            Self::Custom(query) => query,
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
