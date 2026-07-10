//! Breaking news service hot-reload watcher.

use std::{sync::Arc, time::Duration};

use futures::StreamExt;
use lumen_breaking_news::BreakingNewsService;
use lumen_config::schemas::modules::BreakingNewsConfig;

use crate::{bootstrap::breaking_news::topics_from_config, shell::ShellServices};

pub fn spawn(services: &ShellServices) {
    let news = services.breaking_news.clone();
    let config = services.config.config().clone();
    let news_config = &config.modules.breaking_news;

    spawn_topics_watcher(news_config, &news);
    spawn_locale_watcher(news_config, &news);
    spawn_interval_watcher(news_config, &news);
    spawn_notify_watcher(news_config, &news);
    spawn_max_items_watcher(news_config, &news);
    spawn_max_age_watcher(news_config, &news);
}

/// Any topic toggle or the custom topic list changing rebuilds the full
/// subscription list.
fn spawn_topics_watcher(config: &BreakingNewsConfig, news: &Arc<BreakingNewsService>) {
    let config = config.clone();
    let news = news.clone();

    let mut merged = futures::stream::select_all(vec![
        config.topic_world.watch().skip(1).map(|_| ()).boxed(),
        config.topic_local.watch().skip(1).map(|_| ()).boxed(),
        config.topic_business.watch().skip(1).map(|_| ()).boxed(),
        config.topic_technology.watch().skip(1).map(|_| ()).boxed(),
        config.topic_ai.watch().skip(1).map(|_| ()).boxed(),
        config.topic_sports.watch().skip(1).map(|_| ()).boxed(),
        config.topic_science.watch().skip(1).map(|_| ()).boxed(),
        config.topic_health.watch().skip(1).map(|_| ()).boxed(),
        config
            .topic_entertainment
            .watch()
            .skip(1)
            .map(|_| ())
            .boxed(),
        config.custom_topics.watch().skip(1).map(|_| ()).boxed(),
        config.subreddits.watch().skip(1).map(|_| ()).boxed(),
    ]);

    tokio::spawn(async move {
        while merged.next().await.is_some() {
            news.set_topics(topics_from_config(&config));
        }
    });
}

fn spawn_locale_watcher(config: &BreakingNewsConfig, news: &Arc<BreakingNewsService>) {
    let language = config.language.clone();
    let country = config.country.clone();
    let news = news.clone();

    let mut merged = futures::stream::select_all(vec![
        language.watch().skip(1).map(|_| ()).boxed(),
        country.watch().skip(1).map(|_| ()).boxed(),
    ]);

    tokio::spawn(async move {
        while merged.next().await.is_some() {
            news.set_locale(language.get(), country.get());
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
