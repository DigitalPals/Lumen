use lumen_derive::{lumen_config, lumen_enum};
use schemars::{JsonSchema, schema_for};
use serde::{Deserialize, Serialize};

use crate::{
    ClickAction, ConfigProperty,
    docs::{ConfigGroup, GroupDefaults, ModuleInfo, ModuleInfoProvider},
    schemas::styling::{ColorValue, CssToken},
};

/// Reddit headlines from followed subreddits with notifications and a
/// dropdown.
#[lumen_config(bar_button, i18n_prefix = "settings-modules-breaking-news")]
pub struct BreakingNewsConfig {
    /// Subreddit feeds to follow.
    ///
    /// Each feed polls one ranked listing of a subreddit. Omit `sort` to
    /// use the module's default listing. `filter` keeps only headlines
    /// containing at least one of its comma-separated terms; `mute`
    /// hides headlines containing any of its terms.
    ///
    /// ```toml
    /// [[modules.breaking-news.feeds]]
    /// subreddit = "worldnews"
    /// sort = "rising"
    /// mute = "opinion, rumor"
    /// ```
    #[default(vec![NewsFeed { subreddit: String::from("worldnews"), sort: Some(FeedSort::Rising), filter: String::new(), mute: String::new() }])]
    pub feeds: ConfigProperty<Vec<NewsFeed>>,

    /// Listing polled for feeds without an explicit sort. Rising surfaces
    /// stories gaining traction right now (closest to breaking); Hot
    /// favors sustained popularity.
    #[serde(rename = "default-sort")]
    #[default(FeedSort::Hot)]
    pub default_sort: ConfigProperty<FeedSort>,

    /// Polling interval in seconds. Values below 300 are raised to 300:
    /// Reddit's anonymous rate limit cannot sustain faster polling.
    #[serde(rename = "refresh-interval-seconds")]
    #[default(300)]
    pub refresh_interval_seconds: ConfigProperty<u32>,

    /// Show a desktop notification when a fresh story breaks.
    #[default(true)]
    pub notify: ConfigProperty<bool>,

    /// Maximum number of headlines kept for the dropdown.
    #[serde(rename = "max-items")]
    #[default(40)]
    pub max_items: ConfigProperty<u32>,

    /// Hide stories older than this many hours. Set to 0 to show all.
    #[serde(rename = "max-age-hours")]
    #[default(6)]
    pub max_age_hours: ConfigProperty<u32>,

    /// Hide the module while there are no headlines (after clearing, until
    /// new stories arrive).
    #[serde(rename = "hide-when-cleared")]
    #[default(false)]
    pub hide_when_cleared: ConfigProperty<bool>,

    /// Format string for the label.
    ///
    /// ## Placeholders
    ///
    /// - `{{ count }}` - Number of headlines currently held (e.g., "12")
    /// - `{{ unread }}` - Headlines since the dropdown was last opened
    /// - `{{ latest }}` - Most recent headline text
    ///
    /// ## Examples
    ///
    /// - `"{{ count }}"` - "12"
    /// - `"{{ latest }}"` - "Big thing happened"
    #[default(String::from("{{ count }}"))]
    pub format: ConfigProperty<String>,

    /// Module icon.
    #[serde(rename = "icon-name")]
    #[default(String::from("si-reddit-symbolic"))]
    pub icon_name: ConfigProperty<String>,

    /// Display border around button.
    #[serde(rename = "border-show")]
    #[default(false)]
    pub border_show: ConfigProperty<bool>,

    /// Border color token.
    #[serde(rename = "border-color")]
    #[default(ColorValue::Token(CssToken::BorderAccent))]
    pub border_color: ConfigProperty<ColorValue>,

    /// Display module icon.
    #[serde(rename = "icon-show")]
    #[default(true)]
    pub icon_show: ConfigProperty<bool>,

    /// Icon foreground color. Auto selects based on variant for contrast.
    #[serde(rename = "icon-color")]
    #[default(ColorValue::Auto)]
    pub icon_color: ConfigProperty<ColorValue>,

    /// Icon container background color token.
    #[serde(rename = "icon-bg-color")]
    #[default(ColorValue::Token(CssToken::Accent))]
    pub icon_bg_color: ConfigProperty<ColorValue>,

    /// Display unread count label.
    #[serde(rename = "label-show")]
    #[default(true)]
    pub label_show: ConfigProperty<bool>,

    /// Label text color token.
    #[serde(rename = "label-color")]
    #[default(ColorValue::Token(CssToken::Accent))]
    pub label_color: ConfigProperty<ColorValue>,

    /// Max label characters before truncation with ellipsis. Set to 0 to disable.
    #[serde(rename = "label-max-length")]
    #[default(0)]
    pub label_max_length: ConfigProperty<u32>,

    /// Button background color token.
    #[serde(rename = "button-bg-color")]
    #[default(ColorValue::Token(CssToken::BgSurfaceElevated))]
    pub button_bg_color: ConfigProperty<ColorValue>,

    /// Action on left click.
    #[serde(rename = "left-click")]
    #[default(ClickAction::Dropdown(String::from("breaking-news")))]
    pub left_click: ConfigProperty<ClickAction>,

    /// Action on right click.
    #[serde(rename = "right-click")]
    #[default(ClickAction::None)]
    pub right_click: ConfigProperty<ClickAction>,

    /// Action on middle click.
    #[serde(rename = "middle-click")]
    #[default(ClickAction::None)]
    pub middle_click: ConfigProperty<ClickAction>,

    /// Action on scroll up.
    #[serde(rename = "scroll-up")]
    #[default(ClickAction::None)]
    pub scroll_up: ConfigProperty<ClickAction>,

    /// Action on scroll down.
    #[serde(rename = "scroll-down")]
    #[default(ClickAction::None)]
    pub scroll_down: ConfigProperty<ClickAction>,
}

/// One followed subreddit feed.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize, JsonSchema)]
#[serde(rename_all = "kebab-case")]
pub struct NewsFeed {
    /// Subreddit name without the "r/" prefix (e.g. "worldnews").
    pub subreddit: String,
    /// Ranked listing to poll; omitted feeds use the module's
    /// `default-sort`.
    #[serde(default)]
    pub sort: Option<FeedSort>,
    /// Comma-separated terms a headline must contain (case-insensitive);
    /// empty keeps everything.
    #[serde(default)]
    pub filter: String,
    /// Comma-separated terms that hide a headline (case-insensitive).
    #[serde(default)]
    pub mute: String,
}

/// Ranked Reddit listing polled for a feed.
#[lumen_enum(default)]
pub enum FeedSort {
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

impl ModuleInfoProvider for BreakingNewsConfig {
    fn module_info() -> ModuleInfo {
        ModuleInfo {
            name: String::from("breaking-news"),
            schema: || schema_for!(BreakingNewsConfig),
            layout_id: Some(String::from("breaking-news")),
            array_entry: false,
        }
    }

    fn groups() -> Vec<ConfigGroup> {
        GroupDefaults::bar_button()
    }
}

crate::register_module!(BreakingNewsConfig);
