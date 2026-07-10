//! Subreddit picker for the breaking-news module: chips for the current
//! subscriptions plus a search entry that queries Reddit's anonymous
//! subreddit search feed and adds results on click.
//!
//! The backing property stays the comma-separated string, so manual TOML
//! edits and the picker round-trip the same value.

mod row;

use std::sync::{
    Arc,
    atomic::{AtomicU64, Ordering},
};

use lumen_breaking_news::{Subreddit, search_subreddits};
use lumen_config::ConfigProperty;
use lumen_i18n::t;
use relm4::{gtk, gtk::prelude::*, prelude::*};
pub(crate) use row::subreddit_search;

use super::{WatcherHandle, spawn_property_watcher};

/// Wait for the user to stop typing before hitting Reddit.
const DEBOUNCE: std::time::Duration = std::time::Duration::from_millis(400);
const MIN_QUERY_LEN: usize = 2;

pub(crate) struct SubredditSearchControl {
    property: ConfigProperty<String>,
    entry: gtk::SearchEntry,
    chips: gtk::FlowBox,
    results_list: gtk::ListBox,
    status_label: gtk::Label,
    results: Vec<Subreddit>,
    /// Bumped on every keystroke; debounce tasks that wake up stale
    /// abort before touching the network.
    generation: Arc<AtomicU64>,
    _watcher: WatcherHandle,
}

#[derive(Debug)]
pub(crate) enum SubredditSearchMsg {
    QueryChanged,
    Results(u64, Vec<Subreddit>),
    SearchFailed(u64),
    Add(String),
    Remove(String),
    Refresh,
}

impl SimpleComponent for SubredditSearchControl {
    type Init = ConfigProperty<String>;
    type Input = SubredditSearchMsg;
    type Output = ();
    type Root = gtk::Box;
    type Widgets = ();

    fn init_root() -> Self::Root {
        gtk::Box::builder()
            .orientation(gtk::Orientation::Vertical)
            .spacing(8)
            .hexpand(true)
            .build()
    }

    fn init(
        property: Self::Init,
        root: Self::Root,
        sender: ComponentSender<Self>,
    ) -> ComponentParts<Self> {
        let chips = gtk::FlowBox::builder()
            .selection_mode(gtk::SelectionMode::None)
            .column_spacing(6)
            .row_spacing(6)
            .homogeneous(false)
            .build();

        let entry = gtk::SearchEntry::builder()
            .placeholder_text(t("settings-subreddit-search-placeholder"))
            .hexpand(true)
            .build();

        let status_label = gtk::Label::builder()
            .halign(gtk::Align::Start)
            .visible(false)
            .css_classes(["dim-label"])
            .build();

        let results_list = gtk::ListBox::builder()
            .selection_mode(gtk::SelectionMode::None)
            .visible(false)
            .css_classes(["boxed-list"])
            .build();

        {
            let sender = sender.clone();
            entry.connect_search_changed(move |_| {
                sender.input(SubredditSearchMsg::QueryChanged);
            });
        }

        {
            let sender = sender.clone();
            results_list.connect_row_activated(move |_, list_row| {
                if let Some(name) = list_row.widget_name().strip_prefix("sr:") {
                    sender.input(SubredditSearchMsg::Add(name.to_owned()));
                }
            });
        }

        root.append(&chips);
        root.append(&entry);
        root.append(&status_label);
        root.append(&results_list);

        let watcher = {
            let sender = sender.clone();
            spawn_property_watcher(&property, move || {
                sender.input(SubredditSearchMsg::Refresh);
                true
            })
        };

        let model = Self {
            property,
            entry,
            chips,
            results_list,
            status_label,
            results: Vec::new(),
            generation: Arc::new(AtomicU64::new(0)),
            _watcher: watcher,
        };

        model.rebuild_chips(&sender);

        ComponentParts { model, widgets: () }
    }

    fn update(&mut self, msg: Self::Input, sender: ComponentSender<Self>) {
        match msg {
            SubredditSearchMsg::QueryChanged => self.start_search(&sender),
            SubredditSearchMsg::Results(generation, results) => {
                if generation == self.generation.load(Ordering::SeqCst) {
                    self.results = results;
                    self.status_label.set_visible(false);
                    self.rebuild_results(&sender);
                }
            }
            SubredditSearchMsg::SearchFailed(generation) => {
                if generation == self.generation.load(Ordering::SeqCst) {
                    self.results.clear();
                    self.rebuild_results(&sender);
                    self.status_label
                        .set_label(&t("settings-subreddit-search-failed"));
                    self.status_label.set_visible(true);
                }
            }
            SubredditSearchMsg::Add(name) => {
                self.add_subreddit(&name);
                self.entry.set_text("");
                self.results.clear();
                self.rebuild_results(&sender);
            }
            SubredditSearchMsg::Remove(name) => self.remove_subreddit(&name),
            SubredditSearchMsg::Refresh => self.rebuild_chips(&sender),
        }
    }
}

impl SubredditSearchControl {
    fn subscribed(&self) -> Vec<String> {
        self.property
            .get()
            .split(',')
            .map(str::trim)
            .filter(|name| !name.is_empty())
            .map(str::to_owned)
            .collect()
    }

    fn add_subreddit(&self, name: &str) {
        let mut subscribed = self.subscribed();
        if subscribed
            .iter()
            .any(|existing| existing.eq_ignore_ascii_case(name))
        {
            return;
        }
        subscribed.push(name.to_owned());
        self.property.set(subscribed.join(", "));
    }

    fn remove_subreddit(&self, name: &str) {
        let subscribed: Vec<String> = self
            .subscribed()
            .into_iter()
            .filter(|existing| !existing.eq_ignore_ascii_case(name))
            .collect();
        self.property.set(subscribed.join(", "));
    }

    fn start_search(&mut self, sender: &ComponentSender<Self>) {
        let generation = self.generation.fetch_add(1, Ordering::SeqCst) + 1;
        let query = self.entry.text().trim().to_owned();
        self.status_label.set_visible(false);

        if query.len() < MIN_QUERY_LEN {
            self.results.clear();
            self.rebuild_results(sender);
            return;
        }

        self.status_label
            .set_label(&t("settings-subreddit-search-searching"));
        self.status_label.set_visible(true);

        let sender = sender.clone();
        let shared_generation = self.generation.clone();
        tokio::spawn(async move {
            tokio::time::sleep(DEBOUNCE).await;
            // A newer keystroke superseded this task while it slept.
            if shared_generation.load(Ordering::SeqCst) != generation {
                return;
            }

            let client = reqwest::Client::new();
            match search_subreddits(&client, &query).await {
                Ok(results) => sender.input(SubredditSearchMsg::Results(generation, results)),
                Err(err) => {
                    tracing::warn!(error = %err, "subreddit search failed");
                    sender.input(SubredditSearchMsg::SearchFailed(generation));
                }
            }
        });
    }

    fn rebuild_chips(&self, sender: &ComponentSender<Self>) {
        while let Some(child) = self.chips.first_child() {
            self.chips.remove(&child);
        }

        for name in self.subscribed() {
            let button = gtk::Button::builder()
                .label(format!("r/{name}  ✕"))
                .css_classes(["module-chip"])
                .tooltip_text(t("settings-subreddit-search-remove"))
                .build();
            let sender = sender.clone();
            button.connect_clicked(move |_| {
                sender.input(SubredditSearchMsg::Remove(name.clone()));
            });
            self.chips.append(&button);
        }

        self.chips.set_visible(self.chips.first_child().is_some());
    }

    fn rebuild_results(&self, _sender: &ComponentSender<Self>) {
        while let Some(child) = self.results_list.first_child() {
            self.results_list.remove(&child);
        }

        let subscribed = self.subscribed();
        for result in &self.results {
            if subscribed
                .iter()
                .any(|existing| existing.eq_ignore_ascii_case(&result.name))
            {
                continue;
            }

            let label = gtk::Label::builder()
                .halign(gtk::Align::Start)
                .ellipsize(gtk::pango::EllipsizeMode::End)
                .build();
            if result.title.is_empty() || result.title.eq_ignore_ascii_case(&result.name) {
                label.set_label(&format!("r/{}", result.name));
            } else {
                label.set_label(&format!("r/{} — {}", result.name, result.title));
            }

            let list_row = gtk::ListBoxRow::builder()
                .activatable(true)
                .child(&label)
                .build();
            list_row.set_widget_name(&format!("sr:{}", result.name));
            self.results_list.append(&list_row);
        }

        self.results_list
            .set_visible(self.results_list.first_child().is_some());
    }
}
