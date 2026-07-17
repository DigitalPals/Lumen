mod factory;
mod messages;
mod row;
mod watchers;

use std::sync::Arc;

use gtk::prelude::*;
use lumen_breaking_news::{BreakingNewsErrorKind, BreakingNewsService, BreakingNewsStatus};
use lumen_widgets::prelude::*;
use relm4::{
    factory::FactoryVecDeque,
    gtk::{self, gio},
    prelude::*,
};

pub(super) use self::factory::Factory;
use self::{
    messages::{BreakingNewsDropdownCmd, BreakingNewsDropdownInit, BreakingNewsDropdownMsg},
    row::{NewsRow, NewsRowOutput},
};
use crate::{i18n::t, shell::bar::dropdowns::scaled_dimension};

const BASE_WIDTH: f32 = 382.0;
const BASE_HEIGHT: f32 = 512.0;

pub(crate) struct BreakingNewsDropdown {
    news: Arc<BreakingNewsService>,
    scaled_width: i32,
    scaled_height: i32,
    news_list: FactoryVecDeque<NewsRow>,
    has_items: bool,
    fetch_error: Option<BreakingNewsErrorKind>,
}

#[relm4::component(pub(crate))]
impl Component for BreakingNewsDropdown {
    type Init = BreakingNewsDropdownInit;
    type Input = BreakingNewsDropdownMsg;
    type Output = ();
    type CommandOutput = BreakingNewsDropdownCmd;

    view! {
        #[root]
        gtk::Popover {
            set_css_classes: &["dropdown", "network-dropdown", "breaking-news-dropdown"],
            set_has_arrow: false,
            #[watch]
            set_width_request: model.scaled_width,
            #[watch]
            set_height_request: model.scaled_height,

            #[template]
            Dropdown {
                set_overflow: gtk::Overflow::Hidden,

                #[template]
                DropdownHeader {
                    #[template_child]
                    icon {
                        set_visible: true,
                        set_icon_name: Some("si-reddit-symbolic"),
                    },
                    #[template_child]
                    label {
                        set_label: &t!("dropdown-breaking-news-title"),
                    },
                    #[template_child]
                    actions {
                        #[template]
                        GhostButton {
                            add_css_class: "breaking-news-clear",
                            #[watch]
                            set_visible: model.has_items,
                            connect_clicked[sender] => move |_| {
                                sender.input(BreakingNewsDropdownMsg::Clear);
                            },
                            #[template_child]
                            label {
                                set_label: &t!("dropdown-breaking-news-clear"),
                            },
                        },
                    },
                },

                #[template]
                DropdownContent {
                    add_css_class: "network-content",
                    set_vexpand: true,

                    gtk::Label {
                        add_css_class: "network-connection-detail",
                        add_css_class: "error",
                        set_halign: gtk::Align::Start,
                        set_xalign: 0.0,
                        set_wrap: true,
                        set_wrap_mode: gtk::pango::WrapMode::WordChar,
                        #[watch]
                        set_label: &error_message(model.fetch_error.as_ref()),
                        #[watch]
                        set_visible: model.fetch_error.is_some(),
                    },

                    #[template]
                    Card {
                        add_css_class: "network-list",
                        set_overflow: gtk::Overflow::Hidden,
                        set_vexpand: true,
                        #[watch]
                        set_visible: model.has_items,

                        gtk::ScrolledWindow {
                            add_css_class: "network-list-scroll",
                            set_vexpand: true,
                            set_hscrollbar_policy: gtk::PolicyType::Never,

                            #[local_ref]
                            news_list_widget -> gtk::Box {
                                set_orientation: gtk::Orientation::Vertical,
                            },
                        },
                    },

                    gtk::Box {
                        #[watch]
                        set_visible: !model.has_items,

                        #[template]
                        EmptyState {
                            #[template_child]
                            icon {
                                add_css_class: "sm",
                                set_icon_name: Some("si-reddit-symbolic"),
                            },
                            #[template_child]
                            title {
                                set_label: &t!("dropdown-breaking-news-empty-title"),
                            },
                            #[template_child]
                            description {
                                set_label: &t!("dropdown-breaking-news-empty-description"),
                            },
                        },
                    },
                },
            },
        }
    }

    fn init(
        init: Self::Init,
        root: Self::Root,
        sender: ComponentSender<Self>,
    ) -> ComponentParts<Self> {
        let news_list = FactoryVecDeque::builder()
            .launch(gtk::Box::default())
            .forward(sender.input_sender(), |output| match output {
                NewsRowOutput::Open(link) => BreakingNewsDropdownMsg::OpenLink(link),
            });

        let scale = init.config.config().styling.scale.get().value();
        watchers::spawn(&sender, &init.config, &init.news);

        // Opening the dropdown clears the unread badge on the bar button.
        let news = init.news.clone();
        root.connect_show(move |_| news.mark_read());

        let mut model = Self {
            news: init.news,
            scaled_width: scaled_dimension(BASE_WIDTH, scale),
            scaled_height: scaled_dimension(BASE_HEIGHT, scale),
            news_list,
            has_items: false,
            fetch_error: None,
        };

        model.rebuild_rows();

        let news_list_widget = model.news_list.widget();
        let widgets = view_output!();

        ComponentParts { model, widgets }
    }

    fn update(&mut self, msg: Self::Input, _sender: ComponentSender<Self>, root: &Self::Root) {
        match msg {
            BreakingNewsDropdownMsg::OpenLink(link) => {
                // Deferred so the click gesture unwinds before the popover
                // unmaps; tearing down the grab mid-handler crashes GTK on
                // layer-shell surfaces (Wayland protocol error).
                let root = root.clone();
                gtk::glib::idle_add_local_once(move || {
                    root.popdown();
                    open_link(&link);
                });
            }
            BreakingNewsDropdownMsg::Clear => {
                // Row rebuild arrives through the items watcher.
                self.news.clear();
            }
        }
    }

    fn update_cmd(
        &mut self,
        msg: BreakingNewsDropdownCmd,
        _sender: ComponentSender<Self>,
        _root: &Self::Root,
    ) {
        match msg {
            BreakingNewsDropdownCmd::Refresh => {
                self.rebuild_rows();
            }
            BreakingNewsDropdownCmd::ScaleChanged(scale) => {
                self.scaled_width = scaled_dimension(BASE_WIDTH, scale);
                self.scaled_height = scaled_dimension(BASE_HEIGHT, scale);
            }
        }
    }
}

impl BreakingNewsDropdown {
    fn rebuild_rows(&mut self) {
        let items = self.news.items.get();
        self.has_items = !items.is_empty();
        self.fetch_error = match self.news.status.get() {
            BreakingNewsStatus::Error(kind) => Some(kind),
            _ => None,
        };

        let mut rows = self.news_list.guard();
        rows.clear();
        for item in items {
            rows.push_back(item);
        }
    }
}

fn error_message(kind: Option<&BreakingNewsErrorKind>) -> String {
    match kind {
        Some(BreakingNewsErrorKind::RateLimited) => {
            t!("dropdown-breaking-news-rate-limited")
        }
        _ => t!("dropdown-breaking-news-error"),
    }
}

/// Opens a link in the default browser. Deliberately parentless: the bar
/// is a layer-shell surface, and exporting it as a portal parent handle
/// kills the Wayland connection.
fn open_link(link: &str) {
    let launcher = gtk::UriLauncher::new(link);
    launcher.launch(None::<&gtk::Window>, None::<&gio::Cancellable>, |result| {
        if let Err(err) = result {
            tracing::warn!(error = %err, "failed to open news link");
        }
    });
}
