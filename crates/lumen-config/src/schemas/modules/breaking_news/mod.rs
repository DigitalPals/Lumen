use lumen_derive::lumen_config;
use schemars::schema_for;

use crate::{
    ClickAction, ConfigProperty,
    docs::{ConfigGroup, GroupDefaults, ModuleInfo, ModuleInfoProvider},
    schemas::styling::{ColorValue, CssToken},
};

/// Trending headlines for subscribed topics with notifications and a dropdown.
#[lumen_config(bar_button, i18n_prefix = "settings-modules-breaking-news")]
pub struct BreakingNewsConfig {
    /// Subscribe to world news.
    #[serde(rename = "topic-world")]
    #[default(true)]
    pub topic_world: ConfigProperty<bool>,

    /// Subscribe to national/local news for the configured country.
    #[serde(rename = "topic-local")]
    #[default(false)]
    pub topic_local: ConfigProperty<bool>,

    /// Subscribe to business news.
    #[serde(rename = "topic-business")]
    #[default(false)]
    pub topic_business: ConfigProperty<bool>,

    /// Subscribe to technology news.
    #[serde(rename = "topic-technology")]
    #[default(false)]
    pub topic_technology: ConfigProperty<bool>,

    /// Subscribe to artificial intelligence news.
    #[serde(rename = "topic-ai")]
    #[default(false)]
    pub topic_ai: ConfigProperty<bool>,

    /// Subscribe to sports news.
    #[serde(rename = "topic-sports")]
    #[default(false)]
    pub topic_sports: ConfigProperty<bool>,

    /// Subscribe to science news.
    #[serde(rename = "topic-science")]
    #[default(false)]
    pub topic_science: ConfigProperty<bool>,

    /// Subscribe to health news.
    #[serde(rename = "topic-health")]
    #[default(false)]
    pub topic_health: ConfigProperty<bool>,

    /// Subscribe to entertainment news.
    #[serde(rename = "topic-entertainment")]
    #[default(false)]
    pub topic_entertainment: ConfigProperty<bool>,

    /// Extra topics as comma-separated search queries (e.g. "formula 1, rust lang").
    #[serde(rename = "custom-topics")]
    #[default(String::new())]
    pub custom_topics: ConfigProperty<String>,

    /// Subreddits to follow as comma-separated names (e.g. "worldnews, nba").
    #[default(String::new())]
    pub subreddits: ConfigProperty<String>,

    /// Feed language as a BCP 47 tag (e.g. "en-US" or "nl"), or "auto" to
    /// detect from the system locale.
    #[default(String::from("auto"))]
    pub language: ConfigProperty<String>,

    /// Feed country as an ISO 3166-1 alpha-2 code (e.g. "US" or "NL"), or
    /// "auto" to detect from the system locale. The Local topic uses this
    /// country's own news edition.
    #[default(String::from("auto"))]
    pub country: ConfigProperty<String>,

    /// Polling interval in seconds.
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
    #[default(12)]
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
    /// - `{{ count }}` - Unread headline count (e.g., "3")
    /// - `{{ latest }}` - Most recent headline text
    ///
    /// ## Examples
    ///
    /// - `"{{ count }}"` - "3"
    /// - `"{{ latest }}"` - "Big thing happened"
    #[default(String::from("{{ count }}"))]
    pub format: ConfigProperty<String>,

    /// Module icon.
    #[serde(rename = "icon-name")]
    #[default(String::from("ld-newspaper-symbolic"))]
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
