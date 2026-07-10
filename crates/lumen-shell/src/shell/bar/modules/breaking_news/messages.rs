use std::{rc::Rc, sync::Arc};

use lumen_breaking_news::BreakingNewsService;
use lumen_config::ConfigService;
use lumen_widgets::prelude::BarSettings;

use crate::shell::bar::dropdowns::DropdownRegistry;

pub(crate) struct BreakingNewsInit {
    pub settings: BarSettings,
    pub news: Arc<BreakingNewsService>,
    pub config: Arc<ConfigService>,
    pub dropdowns: Rc<DropdownRegistry>,
}

#[derive(Debug)]
pub(crate) enum BreakingNewsMsg {
    LeftClick,
    RightClick,
    MiddleClick,
    ScrollUp,
    ScrollDown,
}

#[derive(Debug)]
pub(crate) enum BreakingNewsCmd {
    UpdateLabel(String),
    UpdateIcon(String),
    UpdateVisible(bool),
}
