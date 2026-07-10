use std::sync::Arc;

use lumen_breaking_news::BreakingNewsService;
use lumen_config::ConfigService;

pub(crate) struct BreakingNewsDropdownInit {
    pub news: Arc<BreakingNewsService>,
    pub config: Arc<ConfigService>,
}

#[derive(Debug)]
pub(crate) enum BreakingNewsDropdownMsg {
    OpenLink(String),
    Clear,
}

#[derive(Debug)]
pub(crate) enum BreakingNewsDropdownCmd {
    Refresh,
    ScaleChanged(f32),
}
