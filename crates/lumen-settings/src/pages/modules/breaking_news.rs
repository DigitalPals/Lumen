//! Breaking News module settings.

use lumen_config::Config;

use crate::{
    editors::{
        number::number_u32, subreddit_search::subreddit_search, text::text, toggle::toggle,
    },
    pages::{
        nav::LeafEntry,
        sections::bar_button::{
            BarButtonFields, actions_section, bar_display_section, colors_section,
        },
        spec::{SectionSpec, page_spec},
    },
};

pub(crate) fn entry(config: &Config) -> LeafEntry {
    let module = &config.modules.breaking_news;

    let fields = BarButtonFields {
        icon_show: &module.icon_show,
        label_show: &module.label_show,
        label_max_length: &module.label_max_length,
        border_show: &module.border_show,
        icon_color: &module.icon_color,
        icon_bg_color: &module.icon_bg_color,
        label_color: &module.label_color,
        button_bg_color: &module.button_bg_color,
        border_color: &module.border_color,
        left_click: &module.left_click,
        right_click: &module.right_click,
        middle_click: &module.middle_click,
        scroll_up: &module.scroll_up,
        scroll_down: &module.scroll_down,
    };

    LeafEntry {
        id: "breaking-news",
        i18n_key: "settings-nav-breaking-news",
        icon: "ld-newspaper-symbolic",
        spec: page_spec(
            "settings-page-breaking-news",
            vec![
                SectionSpec {
                    title_key: "settings-section-topics",
                    items: vec![
                        toggle(&module.topic_world),
                        toggle(&module.topic_local),
                        toggle(&module.topic_business),
                        toggle(&module.topic_technology),
                        toggle(&module.topic_ai),
                        toggle(&module.topic_sports),
                        toggle(&module.topic_science),
                        toggle(&module.topic_health),
                        toggle(&module.topic_entertainment),
                        text(&module.custom_topics),
                        subreddit_search(&module.subreddits),
                    ],
                },
                SectionSpec {
                    title_key: "settings-section-general",
                    items: vec![
                        toggle(&module.notify),
                        toggle(&module.hide_when_cleared),
                        number_u32(&module.refresh_interval_seconds),
                        number_u32(&module.max_items),
                        number_u32(&module.max_age_hours),
                        text(&module.language),
                        text(&module.country),
                        text(&module.format),
                        text(&module.icon_name),
                    ],
                },
                bar_display_section(&fields),
                colors_section(&fields),
                actions_section(&fields),
            ],
        ),
    }
}
