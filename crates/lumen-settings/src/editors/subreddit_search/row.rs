use lumen_config::ConfigProperty;
use relm4::{gtk::prelude::*, prelude::*};

use crate::{
    editors::subreddit_search::SubredditSearchControl,
    pages::spec::SettingRowInit,
    property_handle::PropertyHandle,
    row::RowBehavior,
};

/// Full-width row with subreddit chips and a Reddit search entry, bound
/// to the comma-separated subreddits property.
pub(crate) fn subreddit_search(property: &ConfigProperty<String>) -> SettingRowInit {
    let controller = SubredditSearchControl::builder()
        .launch(property.clone())
        .detach();

    let widget = controller.widget().clone();

    SettingRowInit {
        i18n_key: property.i18n_key(),
        handle: PropertyHandle::new(property, |value: &String| value.clone()),
        control: widget.upcast(),
        keepalive: Box::new(controller),
        full_width: true,
        dirty_badge: None,
        behavior: RowBehavior::Setting,
        unit: None,
    }
}
