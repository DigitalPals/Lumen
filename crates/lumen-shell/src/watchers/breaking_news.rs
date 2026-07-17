//! Breaking news service hot-reload watcher.

use std::{sync::Arc, time::Duration};

use futures::StreamExt;
use lumen_breaking_news::BreakingNewsService;
use lumen_config::schemas::modules::BreakingNewsConfig;

use crate::{bootstrap::breaking_news::feeds_from_config, shell::ShellServices};

/// Settle time before a feed-list change restarts polling: the settings
/// editor commits on every keystroke in the filter entries, and each
/// restart refetches Reddit.
const FEEDS_DEBOUNCE: Duration = Duration::from_millis(500);

pub fn spawn(services: &ShellServices) {
    let news = services.breaking_news.clone();
    let config = services.config.config().clone();
    let news_config = &config.modules.breaking_news;

    spawn_feeds_watcher(news_config, &news);
    spawn_interval_watcher(news_config, &news);
    spawn_notify_watcher(news_config, &news);
    spawn_max_items_watcher(news_config, &news);
    spawn_max_age_watcher(news_config, &news);
}

/// The feed list or the default sort changing rebuilds the full
/// subscription list, after a short debounce.
fn spawn_feeds_watcher(config: &BreakingNewsConfig, news: &Arc<BreakingNewsService>) {
    let config = config.clone();
    let news = news.clone();

    let mut merged = futures::stream::select_all(vec![
        config.feeds.watch().skip(1).map(|_| ()).boxed(),
        config.default_sort.watch().skip(1).map(|_| ()).boxed(),
    ]);

    tokio::spawn(async move {
        while merged.next().await.is_some() {
            // Absorb the burst of per-keystroke edits before restarting.
            loop {
                tokio::select! {
                    () = tokio::time::sleep(FEEDS_DEBOUNCE) => break,
                    next = merged.next() => {
                        if next.is_none() {
                            break;
                        }
                    }
                }
            }
            news.set_feeds(feeds_from_config(&config));
        }
    });
}

fn spawn_interval_watcher(config: &BreakingNewsConfig, news: &Arc<BreakingNewsService>) {
    let mut stream = config.refresh_interval_seconds.watch();
    let news = news.clone();

    tokio::spawn(async move {
        stream.next().await;

        while let Some(interval_secs) = stream.next().await {
            news.set_poll_interval(Duration::from_secs(u64::from(interval_secs)));
        }
    });
}

fn spawn_notify_watcher(config: &BreakingNewsConfig, news: &Arc<BreakingNewsService>) {
    let mut stream = config.notify.watch();
    let news = news.clone();

    tokio::spawn(async move {
        stream.next().await;

        while let Some(notify) = stream.next().await {
            news.set_notify(notify);
        }
    });
}

fn spawn_max_items_watcher(config: &BreakingNewsConfig, news: &Arc<BreakingNewsService>) {
    let mut stream = config.max_items.watch();
    let news = news.clone();

    tokio::spawn(async move {
        stream.next().await;

        while let Some(max_items) = stream.next().await {
            news.set_max_items(max_items as usize);
        }
    });
}

fn spawn_max_age_watcher(config: &BreakingNewsConfig, news: &Arc<BreakingNewsService>) {
    let mut stream = config.max_age_hours.watch();
    let news = news.clone();

    tokio::spawn(async move {
        stream.next().await;

        while let Some(max_age_hours) = stream.next().await {
            news.set_max_age_hours(max_age_hours);
        }
    });
}
