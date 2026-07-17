//! One followed feed: subreddit name, sort dropdown, keyword filter
//! entries, and a remove button.

use lumen_config::{
    EnumVariants,
    schemas::modules::{FeedSort, NewsFeed},
};
use lumen_i18n::t;
use relm4::{factory::FactoryView, gtk, gtk::prelude::*, prelude::*};
use serde::{
    Deserialize,
    de::value::{Error as SerdeValueError, StrDeserializer},
};

pub(super) struct FeedRow {
    pub(super) subreddit: String,
    sort: Option<FeedSort>,
    filter: String,
    mute: String,
    filter_entry: gtk::Entry,
    mute_entry: gtk::Entry,
}

#[derive(Debug)]
pub(super) enum FeedRowMsg {
    SortSelected(u32),
    FilterChanged,
    MuteChanged,
}

#[derive(Debug)]
pub(super) enum FeedRowOutput {
    Remove(DynamicIndex),
    Changed,
}

impl FeedRow {
    pub(super) fn to_config(&self) -> NewsFeed {
        NewsFeed {
            subreddit: self.subreddit.clone(),
            sort: self.sort,
            filter: self.filter.clone(),
            mute: self.mute.clone(),
        }
    }
}

#[relm4::factory(pub(super))]
impl FactoryComponent for FeedRow {
    type Init = NewsFeed;
    type Input = FeedRowMsg;
    type Output = FeedRowOutput;
    type CommandOutput = ();
    type ParentWidget = gtk::Box;

    view! {
        #[root]
        gtk::Box {
            add_css_class: "news-feed-card",
            set_orientation: gtk::Orientation::Vertical,

            gtk::Box {
                add_css_class: "news-feed-header",
                set_orientation: gtk::Orientation::Horizontal,

                gtk::Label {
                    add_css_class: "news-feed-name",
                    set_xalign: 0.0,
                    set_hexpand: true,
                    set_ellipsize: gtk::pango::EllipsizeMode::End,
                    set_label: &format!("r/{}", self.subreddit),
                },

                #[name = "sort_dropdown"]
                gtk::DropDown {
                    add_css_class: "news-feed-sort",
                    set_tooltip_text: Some(&t("settings-news-feed-sort-tooltip")),
                },

                gtk::Button {
                    add_css_class: "ghost-icon",
                    set_icon_name: "ld-trash-2-symbolic",
                    set_cursor_from_name: Some("pointer"),
                    set_tooltip_text: Some(&t("settings-news-feed-remove")),
                    connect_clicked[sender, index] => move |_button| {
                        let _ = sender.output(FeedRowOutput::Remove(index.clone()));
                    },
                },
            },

            gtk::Box {
                add_css_class: "news-feed-filters",
                set_orientation: gtk::Orientation::Horizontal,

                #[name = "filter_entry"]
                gtk::Entry {
                    add_css_class: "news-feed-term-entry",
                    set_placeholder_text: Some(&t("settings-news-feed-filter-placeholder")),
                    set_hexpand: true,
                    set_tooltip_text: Some(&t("settings-news-feed-filter-tooltip")),
                    connect_changed => FeedRowMsg::FilterChanged,
                },

                #[name = "mute_entry"]
                gtk::Entry {
                    add_css_class: "news-feed-term-entry",
                    set_placeholder_text: Some(&t("settings-news-feed-mute-placeholder")),
                    set_hexpand: true,
                    set_tooltip_text: Some(&t("settings-news-feed-mute-tooltip")),
                    connect_changed => FeedRowMsg::MuteChanged,
                },
            },
        }
    }

    fn init_model(feed: Self::Init, _index: &DynamicIndex, _sender: FactorySender<Self>) -> Self {
        Self {
            subreddit: feed.subreddit,
            sort: feed.sort,
            filter: feed.filter,
            mute: feed.mute,
            filter_entry: gtk::Entry::new(),
            mute_entry: gtk::Entry::new(),
        }
    }

    fn init_widgets(
        &mut self,
        index: &DynamicIndex,
        root: Self::Root,
        _returned_widget: &<Self::ParentWidget as FactoryView>::ReturnedWidget,
        sender: FactorySender<Self>,
    ) -> Self::Widgets {
        let widgets = view_output!();

        widgets.filter_entry.set_text(&self.filter);
        widgets.mute_entry.set_text(&self.mute);

        let labels = sort_labels();
        let string_list =
            gtk::StringList::new(&labels.iter().map(String::as_str).collect::<Vec<_>>());
        widgets.sort_dropdown.set_model(Some(&string_list));
        widgets.sort_dropdown.set_selected(sort_index(self.sort));

        let sort_sender = sender.input_sender().clone();
        widgets
            .sort_dropdown
            .connect_selected_notify(move |dropdown| {
                let _ = sort_sender.send(FeedRowMsg::SortSelected(dropdown.selected()));
            });

        self.filter_entry = widgets.filter_entry.clone();
        self.mute_entry = widgets.mute_entry.clone();

        widgets
    }

    fn update(&mut self, msg: Self::Input, sender: FactorySender<Self>) {
        match msg {
            FeedRowMsg::SortSelected(index) => {
                self.sort = sort_from_index(index);
                let _ = sender.output(FeedRowOutput::Changed);
            }
            FeedRowMsg::FilterChanged => {
                self.filter = self.filter_entry.text().to_string();
                let _ = sender.output(FeedRowOutput::Changed);
            }
            FeedRowMsg::MuteChanged => {
                self.mute = self.mute_entry.text().to_string();
                let _ = sender.output(FeedRowOutput::Changed);
            }
        }
    }
}

/// Dropdown labels: "Default" (use the module's default sort) followed by
/// the concrete listings.
fn sort_labels() -> Vec<String> {
    let mut labels = vec![t("settings-news-feed-sort-default")];
    labels.extend(FeedSort::variants().iter().map(|variant| {
        let resolved = t(variant.fluent_key);
        if resolved == variant.fluent_key {
            variant.value.to_owned()
        } else {
            resolved
        }
    }));
    labels
}

fn sort_index(sort: Option<FeedSort>) -> u32 {
    let Some(sort) = sort else {
        return 0;
    };

    FeedSort::variants()
        .iter()
        .position(|variant| sort_from_value(variant.value) == Some(sort))
        .map_or(0, |position| position as u32 + 1)
}

fn sort_from_index(index: u32) -> Option<FeedSort> {
    if index == 0 {
        return None;
    }
    let variant = FeedSort::variants().get(index as usize - 1)?;
    sort_from_value(variant.value)
}

fn sort_from_value(value: &str) -> Option<FeedSort> {
    let deserializer: StrDeserializer<'_, SerdeValueError> = StrDeserializer::new(value);
    FeedSort::deserialize(deserializer).ok()
}
