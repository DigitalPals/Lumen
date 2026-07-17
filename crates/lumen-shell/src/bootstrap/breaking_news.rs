use std::{sync::Arc, time::Duration};

use lumen_breaking_news::{BreakingNewsService, Feed, SortMode};
use lumen_config::schemas::modules::{BreakingNewsConfig, FeedSort, ModulesConfig};

pub(super) fn build_breaking_news_service(modules: &ModulesConfig) -> Arc<BreakingNewsService> {
    let cfg = &modules.breaking_news;

    Arc::new(
        BreakingNewsService::builder()
            .feeds(feeds_from_config(cfg))
            .poll_interval(Duration::from_secs(u64::from(
                cfg.refresh_interval_seconds.get(),
            )))
            .notify(cfg.notify.get())
            .max_items(cfg.max_items.get() as usize)
            .max_age_hours(cfg.max_age_hours.get())
            .build(),
    )
}

/// Builds the feed subscription list from the config, resolving feeds
/// without an explicit sort against the module's default sort.
pub(crate) fn feeds_from_config(cfg: &BreakingNewsConfig) -> Vec<Feed> {
    let default_sort = cfg.default_sort.get();

    cfg.feeds
        .get()
        .iter()
        .filter(|feed| !feed.subreddit.trim().is_empty())
        .map(|feed| Feed {
            subreddit: feed.subreddit.trim().to_owned(),
            sort: sort_mode(feed.sort.unwrap_or(default_sort)),
            include: split_terms(&feed.filter),
            exclude: split_terms(&feed.mute),
        })
        .collect()
}

fn sort_mode(sort: FeedSort) -> SortMode {
    match sort {
        FeedSort::Hot => SortMode::Hot,
        FeedSort::Rising => SortMode::Rising,
        FeedSort::TopHour => SortMode::TopHour,
        FeedSort::TopDay => SortMode::TopDay,
        FeedSort::New => SortMode::New,
    }
}

fn split_terms(terms: &str) -> Vec<String> {
    terms
        .split(',')
        .map(str::trim)
        .filter(|term| !term.is_empty())
        .map(str::to_owned)
        .collect()
}
