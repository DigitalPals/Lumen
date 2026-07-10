use std::{sync::Arc, time::Duration};

use lumen_breaking_news::{BreakingNewsService, Topic};
use lumen_config::schemas::modules::{BreakingNewsConfig, ModulesConfig};

pub(super) fn build_breaking_news_service(modules: &ModulesConfig) -> Arc<BreakingNewsService> {
    let cfg = &modules.breaking_news;

    Arc::new(
        BreakingNewsService::builder()
            .topics(topics_from_config(cfg))
            .language(cfg.language.get())
            .country(cfg.country.get())
            .poll_interval(Duration::from_secs(u64::from(
                cfg.refresh_interval_seconds.get(),
            )))
            .notify(cfg.notify.get())
            .max_items(cfg.max_items.get() as usize)
            .max_age_hours(cfg.max_age_hours.get())
            .build(),
    )
}

/// Builds the topic subscription list from the config toggles plus the
/// comma-separated custom search queries.
pub(crate) fn topics_from_config(cfg: &BreakingNewsConfig) -> Vec<Topic> {
    let toggles = [
        (cfg.topic_world.get(), Topic::World),
        (cfg.topic_local.get(), Topic::Local),
        (cfg.topic_business.get(), Topic::Business),
        (cfg.topic_technology.get(), Topic::Technology),
        (cfg.topic_ai.get(), Topic::Ai),
        (cfg.topic_sports.get(), Topic::Sports),
        (cfg.topic_science.get(), Topic::Science),
        (cfg.topic_health.get(), Topic::Health),
        (cfg.topic_entertainment.get(), Topic::Entertainment),
    ];

    let mut topics: Vec<Topic> = toggles
        .into_iter()
        .filter_map(|(enabled, topic)| enabled.then_some(topic))
        .collect();

    for query in cfg.custom_topics.get().split(',') {
        let query = query.trim();
        if !query.is_empty() {
            topics.push(Topic::Custom(query.to_owned()));
        }
    }

    for subreddit in cfg.subreddits.get().split(',') {
        let subreddit = subreddit.trim();
        if !subreddit.is_empty() {
            topics.push(Topic::Subreddit(subreddit.to_owned()));
        }
    }

    topics
}
