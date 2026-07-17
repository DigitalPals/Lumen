use lumen_config::{ConfigProperty, schemas::modules::NewsFeed};
use relm4::{gtk::prelude::*, prelude::*};

use crate::{
    editors::news_feeds::NewsFeedsControl, pages::spec::SettingRowInit,
    property_handle::PropertyHandle, row::RowBehavior,
};

/// Full-width row with preset chips, one card per followed feed, and a
/// Reddit search entry, bound to the feed list property.
pub(crate) fn news_feeds(property: &ConfigProperty<Vec<NewsFeed>>) -> SettingRowInit {
    let controller = NewsFeedsControl::builder()
        .launch(property.clone())
        .detach();

    let widget = controller.widget().clone();

    SettingRowInit {
        i18n_key: property.i18n_key(),
        handle: PropertyHandle::new(property, |feeds| feeds.len().to_string()),
        control: widget.upcast(),
        keepalive: Box::new(controller),
        full_width: true,
        dirty_badge: None,
        behavior: RowBehavior::Setting,
        unit: None,
    }
}
