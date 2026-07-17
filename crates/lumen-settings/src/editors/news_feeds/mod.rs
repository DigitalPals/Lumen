//! Feed list editor for the breaking-news module: preset chips for
//! popular news subreddits, a card per followed feed with its own sort
//! and keyword filters, and a Reddit search to add anything else.

mod feed_row;
mod row;

use std::{
    collections::HashMap,
    sync::{
        Arc,
        atomic::{AtomicU64, Ordering},
    },
};

use feed_row::{FeedRow, FeedRowOutput};
use lumen_breaking_news::{Subreddit, search_subreddits};
use lumen_config::{ConfigProperty, schemas::modules::NewsFeed};
use lumen_i18n::t;
use relm4::{gtk, gtk::prelude::*, prelude::*};
pub(crate) use row::news_feeds;

use super::{WatcherHandle, spawn_property_watcher};

/// Wait for the user to stop typing before hitting Reddit.
const DEBOUNCE: std::time::Duration = std::time::Duration::from_millis(400);
const MIN_QUERY_LEN: usize = 2;

/// Queries remembered per session; retyping (or backspacing to) a query
/// already answered never re-hits Reddit.
const SEARCH_CACHE_CAP: usize = 64;

/// Popular news subreddits offered as one-click presets.
const PRESETS: &[(&str, &str)] = &[
    ("settings-news-preset-world", "worldnews"),
    ("settings-news-preset-us", "news"),
    ("settings-news-preset-europe", "europe"),
    ("settings-news-preset-netherlands", "thenetherlands"),
    ("settings-news-preset-technology", "technology"),
    ("settings-news-preset-science", "science"),
    ("settings-news-preset-sports", "sports"),
    ("settings-news-preset-economy", "economics"),
    ("settings-news-preset-ai", "artificial"),
];

pub(crate) struct NewsFeedsControl {
    property: ConfigProperty<Vec<NewsFeed>>,
    rows: FactoryVecDeque<FeedRow>,
    presets: gtk::FlowBox,
    entry: gtk::SearchEntry,
    results_list: gtk::ListBox,
    status_label: gtk::Label,
    results: Vec<Subreddit>,
    search_cache: HashMap<String, Vec<Subreddit>>,
    client: reqwest::Client,
    /// Bumped on every keystroke; debounce tasks that wake up stale
    /// abort before touching the network.
    generation: Arc<AtomicU64>,
    _watcher: WatcherHandle,
}

#[derive(Debug)]
pub(crate) enum NewsFeedsMsg {
    TogglePreset(&'static str),
    QueryChanged,
    Results(u64, String, Vec<Subreddit>),
    SearchFailed(u64),
    Add(String),
    Remove(DynamicIndex),
    RowChanged,
    Refresh,
}

impl SimpleComponent for NewsFeedsControl {
    type Init = ConfigProperty<Vec<NewsFeed>>;
    type Input = NewsFeedsMsg;
    type Output = ();
    type Root = gtk::Box;
    type Widgets = ();

    fn init_root() -> Self::Root {
        gtk::Box::builder()
            .orientation(gtk::Orientation::Vertical)
            .spacing(8)
            .hexpand(true)
            .css_classes(["news-feeds-control"])
            .build()
    }

    fn init(
        property: Self::Init,
        root: Self::Root,
        sender: ComponentSender<Self>,
    ) -> ComponentParts<Self> {
        let presets = gtk::FlowBox::builder()
            .selection_mode(gtk::SelectionMode::None)
            .column_spacing(6)
            .row_spacing(6)
            .homogeneous(false)
            .build();

        let row_list = gtk::Box::builder()
            .orientation(gtk::Orientation::Vertical)
            .css_classes(["news-feed-list"])
            .build();

        let rows = FactoryVecDeque::builder().launch(row_list.clone()).forward(
            sender.input_sender(),
            |output| match output {
                FeedRowOutput::Remove(index) => NewsFeedsMsg::Remove(index),
                FeedRowOutput::Changed => NewsFeedsMsg::RowChanged,
            },
        );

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
                sender.input(NewsFeedsMsg::QueryChanged);
            });
        }

        {
            let sender = sender.clone();
            results_list.connect_row_activated(move |_, list_row| {
                if let Some(name) = list_row.widget_name().strip_prefix("sr:") {
                    sender.input(NewsFeedsMsg::Add(name.to_owned()));
                }
            });
        }

        root.append(&presets);
        root.append(&row_list);
        root.append(&entry);
        root.append(&status_label);
        root.append(&results_list);

        let watcher = {
            let sender = sender.clone();
            spawn_property_watcher(&property, move || {
                sender.input(NewsFeedsMsg::Refresh);
                true
            })
        };

        let mut model = Self {
            property,
            rows,
            presets,
            entry,
            results_list,
            status_label,
            results: Vec::new(),
            search_cache: HashMap::new(),
            client: reqwest::Client::new(),
            generation: Arc::new(AtomicU64::new(0)),
            _watcher: watcher,
        };

        {
            let mut guard = model.rows.guard();
            for feed in model.property.get() {
                guard.push_back(feed);
            }
        }
        model.rebuild_presets(&sender);

        ComponentParts { model, widgets: () }
    }

    fn update(&mut self, msg: Self::Input, sender: ComponentSender<Self>) {
        match msg {
            NewsFeedsMsg::TogglePreset(subreddit) => {
                let followed = self
                    .rows
                    .iter()
                    .position(|row| row.subreddit.eq_ignore_ascii_case(subreddit));
                match followed {
                    Some(position) => {
                        self.rows.guard().remove(position);
                    }
                    None => {
                        self.rows.guard().push_back(new_feed(subreddit));
                    }
                }
                self.commit(&sender);
            }
            NewsFeedsMsg::QueryChanged => self.start_search(&sender),
            NewsFeedsMsg::Results(generation, query, results) => {
                if self.search_cache.len() >= SEARCH_CACHE_CAP {
                    self.search_cache.clear();
                }
                self.search_cache.insert(query, results.clone());

                if generation == self.generation.load(Ordering::SeqCst) {
                    self.results = results;
                    self.status_label.set_visible(false);
                    self.rebuild_results(&sender);
                }
            }
            NewsFeedsMsg::SearchFailed(generation) => {
                if generation == self.generation.load(Ordering::SeqCst) {
                    self.results.clear();
                    self.rebuild_results(&sender);
                    self.status_label
                        .set_label(&t("settings-subreddit-search-failed"));
                    self.status_label.set_visible(true);
                }
            }
            NewsFeedsMsg::Add(name) => {
                let already = self
                    .rows
                    .iter()
                    .any(|row| row.subreddit.eq_ignore_ascii_case(&name));
                if !already {
                    self.rows.guard().push_back(new_feed(&name));
                    self.commit(&sender);
                }
                self.entry.set_text("");
                self.results.clear();
                self.rebuild_results(&sender);
            }
            NewsFeedsMsg::Remove(index) => {
                self.rows.guard().remove(index.current_index());
                self.commit(&sender);
            }
            NewsFeedsMsg::RowChanged => self.commit(&sender),
            NewsFeedsMsg::Refresh => self.on_refresh(&sender),
        }
    }
}

fn new_feed(subreddit: &str) -> NewsFeed {
    NewsFeed {
        subreddit: subreddit.to_owned(),
        sort: None,
        filter: String::new(),
        mute: String::new(),
    }
}

impl NewsFeedsControl {
    fn commit(&self, sender: &ComponentSender<Self>) {
        let feeds: Vec<NewsFeed> = self.rows.iter().map(FeedRow::to_config).collect();
        self.property.set(feeds);
        self.rebuild_presets(sender);
    }

    fn on_refresh(&mut self, sender: &ComponentSender<Self>) {
        let incoming = self.property.get();
        let current: Vec<NewsFeed> = self.rows.iter().map(FeedRow::to_config).collect();

        if incoming != current {
            let mut guard = self.rows.guard();
            guard.clear();
            for feed in incoming {
                guard.push_back(feed);
            }
        }

        self.rebuild_presets(sender);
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

        // Already answered this session: serve from memory, skip Reddit.
        let cache_key = query.to_lowercase();
        if let Some(results) = self.search_cache.get(&cache_key) {
            self.results = results.clone();
            self.rebuild_results(sender);
            return;
        }

        self.status_label
            .set_label(&t("settings-subreddit-search-searching"));
        self.status_label.set_visible(true);

        let sender = sender.clone();
        let client = self.client.clone();
        let shared_generation = self.generation.clone();
        tokio::spawn(async move {
            tokio::time::sleep(DEBOUNCE).await;
            // A newer keystroke superseded this task while it slept.
            if shared_generation.load(Ordering::SeqCst) != generation {
                return;
            }

            match search_subreddits(&client, &query).await {
                Ok(results) => {
                    sender.input(NewsFeedsMsg::Results(generation, cache_key, results));
                }
                Err(err) => {
                    tracing::warn!(error = %err, "subreddit search failed");
                    sender.input(NewsFeedsMsg::SearchFailed(generation));
                }
            }
        });
    }

    fn rebuild_presets(&self, sender: &ComponentSender<Self>) {
        while let Some(child) = self.presets.first_child() {
            self.presets.remove(&child);
        }

        for (fluent_key, subreddit) in PRESETS {
            let followed = self
                .rows
                .iter()
                .any(|row| row.subreddit.eq_ignore_ascii_case(subreddit));

            let mut classes = vec!["module-chip", "preset-chip"];
            if followed {
                classes.push("chip-selected");
            }

            let button = gtk::Button::builder()
                .label(t(fluent_key))
                .css_classes(classes)
                .tooltip_text(format!("r/{subreddit}"))
                .build();
            button.set_cursor_from_name(Some("pointer"));

            let sender = sender.clone();
            button.connect_clicked(move |_| {
                sender.input(NewsFeedsMsg::TogglePreset(subreddit));
            });
            self.presets.append(&button);
        }
    }

    fn rebuild_results(&self, _sender: &ComponentSender<Self>) {
        while let Some(child) = self.results_list.first_child() {
            self.results_list.remove(&child);
        }

        for result in &self.results {
            let followed = self
                .rows
                .iter()
                .any(|row| row.subreddit.eq_ignore_ascii_case(&result.name));
            if followed {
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
