use chrono::{DateTime, Utc};

/// Ranked subreddit listing to poll for a feed.
///
/// Reddit's open Atom feeds carry no score or flair metadata, so which
/// listing is fetched *is* the filter: `Rising` is Reddit's trending
/// signal and the closest thing to breaking news, while `Hot` favors
/// sustained popularity.
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq, Hash)]
pub enum SortMode {
    /// Sustained popularity (Reddit's default listing).
    #[default]
    Hot,
    /// Posts gaining velocity right now; the closest to breaking.
    Rising,
    /// Highest scored posts of the last hour.
    TopHour,
    /// Highest scored posts of the last day.
    TopDay,
    /// Newest submissions, unranked.
    New,
}

impl SortMode {
    /// Stable identifier used in dedup bookkeeping keys.
    pub(crate) fn key(self) -> &'static str {
        match self {
            Self::Hot => "hot",
            Self::Rising => "rising",
            Self::TopHour => "top-hour",
            Self::TopDay => "top-day",
            Self::New => "new",
        }
    }

    /// How many items from the head of the listing count as breaking.
    ///
    /// Rising and Top-of-the-hour are already breaking-shaped, so the
    /// whole (short) listing qualifies; Hot and Top-of-the-day rank by
    /// longer-lived popularity, so only the very head counts.
    pub(crate) fn breaking_window(self) -> usize {
        match self {
            Self::Hot | Self::TopDay => 10,
            Self::Rising => 25,
            Self::TopHour | Self::New => 15,
        }
    }
}

/// A subreddit feed subscription.
#[derive(Debug, Clone, Default, PartialEq)]
pub struct Feed {
    /// Subreddit name without the `r/` prefix.
    pub subreddit: String,
    /// Which ranked listing to poll.
    pub sort: SortMode,
    /// Keep only headlines containing at least one of these terms
    /// (case-insensitive); empty keeps everything.
    pub include: Vec<String>,
    /// Hide headlines containing any of these terms (case-insensitive).
    pub exclude: Vec<String>,
}

impl Feed {
    /// Creates a feed with no keyword filters.
    pub fn new(subreddit: impl Into<String>, sort: SortMode) -> Self {
        Self {
            subreddit: subreddit.into(),
            sort,
            include: Vec::new(),
            exclude: Vec::new(),
        }
    }

    /// Stable identifier used for deduplication bookkeeping. Includes the
    /// sort so switching a feed's listing reseeds silently instead of
    /// re-announcing stories.
    pub(crate) fn key(&self) -> String {
        format!("{}:{}", self.subreddit.to_lowercase(), self.sort.key())
    }

    /// Human-readable feed label, e.g. `r/worldnews`.
    pub fn label(&self) -> String {
        format!("r/{}", self.subreddit)
    }

    /// Whether a headline passes this feed's keyword filters.
    pub(crate) fn admits(&self, title: &str) -> bool {
        if self.include.is_empty() && self.exclude.is_empty() {
            return true;
        }

        let title = title.to_lowercase();
        let matches = |term: &String| {
            let term = term.to_lowercase();
            !term.is_empty() && title.contains(&term)
        };

        if self.exclude.iter().any(matches) {
            return false;
        }
        self.include.is_empty() || self.include.iter().any(matches)
    }
}

/// A single headline from a followed subreddit feed.
#[derive(Debug, Clone, PartialEq)]
pub struct NewsItem {
    /// Stable identifier (the Reddit post ID, falls back to the link).
    pub id: String,
    /// Headline text.
    pub title: String,
    /// URL of the linked article, or the Reddit comments page for self
    /// posts.
    pub link: String,
    /// URL of the Reddit comments page.
    pub comments: String,
    /// Domain of the linked article, when the post links off-site.
    pub source: Option<String>,
    /// Subreddit the item belongs to, without the `r/` prefix. Parsed
    /// from the entry's comments link, so items from combined
    /// multi-subreddit listings stay attributable to their feed.
    pub subreddit: String,
    /// Publication timestamp, when the feed provides it.
    pub published: Option<DateTime<Utc>>,
    /// Plain-text excerpt of the post body, for self posts that carry
    /// one.
    pub excerpt: Option<String>,
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn admits_everything_without_filters() {
        let feed = Feed::new("worldnews", SortMode::Hot);
        assert!(feed.admits("Anything at all"));
    }

    #[test]
    fn admits_applies_exclude_before_include() {
        let mut feed = Feed::new("worldnews", SortMode::Hot);
        feed.include = vec![String::from("earthquake")];
        feed.exclude = vec![String::from("opinion")];

        assert!(feed.admits("Major Earthquake strikes"));
        assert!(!feed.admits("Opinion: earthquake response"));
        assert!(!feed.admits("Unrelated headline"));
    }

    #[test]
    fn admits_ignores_empty_terms() {
        let mut feed = Feed::new("worldnews", SortMode::Hot);
        feed.exclude = vec![String::new()];
        assert!(feed.admits("Anything"));
    }

    #[test]
    fn key_includes_sort() {
        assert_eq!(
            Feed::new("WorldNews", SortMode::Rising).key(),
            "worldnews:rising"
        );
    }
}
