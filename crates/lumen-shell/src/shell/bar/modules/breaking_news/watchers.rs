use std::sync::Arc;

use lumen_breaking_news::BreakingNewsService;
use lumen_config::schemas::modules::BreakingNewsConfig;
use lumen_widgets::watch;
use relm4::ComponentSender;

use super::{BreakingNewsModule, messages::BreakingNewsCmd};

pub(super) fn spawn_watchers(
    sender: &ComponentSender<BreakingNewsModule>,
    config: &BreakingNewsConfig,
    news: &Arc<BreakingNewsService>,
) {
    let items = news.items.clone();
    let unread = news.unread.clone();
    let format = config.format.clone();
    let icon = config.icon_name.clone();
    let hide_when_cleared = config.hide_when_cleared.clone();

    watch!(
        sender,
        [
            items.watch(),
            unread.watch(),
            format.watch(),
            icon.watch(),
            hide_when_cleared.watch()
        ],
        |out| {
            let latest = items
                .get()
                .first()
                .map(|item| item.title.clone())
                .unwrap_or_default();
            let label = format_label(&format.get(), unread.get(), &latest);
            let _ = out.send(BreakingNewsCmd::UpdateLabel(label));
            let _ = out.send(BreakingNewsCmd::UpdateIcon(icon.get()));
            let _ = out.send(BreakingNewsCmd::UpdateVisible(super::compute_visibility(
                !items.get().is_empty(),
                hide_when_cleared.get(),
            )));
        }
    );
}

fn format_label(format: &str, count: u32, latest: &str) -> String {
    format
        .replace("{{ count }}", &count.to_string())
        .replace("{{count}}", &count.to_string())
        .replace("{{ latest }}", latest)
        .replace("{{latest}}", latest)
}
