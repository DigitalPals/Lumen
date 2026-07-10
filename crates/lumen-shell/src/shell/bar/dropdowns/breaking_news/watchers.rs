use std::sync::Arc;

use lumen_breaking_news::BreakingNewsService;
use lumen_config::ConfigService;
use lumen_widgets::watch;
use relm4::ComponentSender;

use super::{BreakingNewsDropdown, messages::BreakingNewsDropdownCmd};

pub(super) fn spawn(
    sender: &ComponentSender<BreakingNewsDropdown>,
    config: &Arc<ConfigService>,
    news: &Arc<BreakingNewsService>,
) {
    let scale = config.config().styling.scale.clone();
    watch!(sender, [scale.watch()], |out| {
        let _ = out.send(BreakingNewsDropdownCmd::ScaleChanged(scale.get().value()));
    });

    let items = news.items.clone();
    let status = news.status.clone();
    watch!(sender, [items.watch(), status.watch()], |out| {
        let _ = out.send(BreakingNewsDropdownCmd::Refresh);
    });
}
