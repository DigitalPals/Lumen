use std::sync::Arc;

use chrono::Utc;
use gtk::{pango, prelude::*};
use lumen_breaking_news::NewsItem;
use relm4::{gtk, prelude::*};

use crate::i18n::t;

pub(super) struct NewsRow {
    title: String,
    detail: String,
    link: String,
    comments: String,
    excerpt: Option<String>,
    expanded: bool,
}

#[derive(Debug)]
pub(super) enum NewsRowInput {
    ToggleExpanded,
    OpenArticle,
    OpenComments,
}

#[derive(Debug)]
pub(super) enum NewsRowOutput {
    Open(String),
}

#[relm4::factory(pub(super))]
impl FactoryComponent for NewsRow {
    type Init = Arc<NewsItem>;
    type Input = NewsRowInput;
    type Output = NewsRowOutput;
    type CommandOutput = ();
    type ParentWidget = gtk::Box;

    view! {
        gtk::Box {
            add_css_class: "network-connection-card",
            add_css_class: "breaking-news-row",
            set_orientation: gtk::Orientation::Vertical,

            #[name = "row_body"]
            gtk::Box {
                set_orientation: gtk::Orientation::Horizontal,
                set_hexpand: true,

                gtk::Box {
                    add_css_class: "network-connection-info",
                    set_orientation: gtk::Orientation::Vertical,
                    set_hexpand: true,

                    gtk::Label {
                        add_css_class: "network-connection-name",
                        set_xalign: 0.0,
                        set_wrap: true,
                        set_wrap_mode: pango::WrapMode::WordChar,
                        set_max_width_chars: 1,
                        #[watch]
                        set_lines: if self.expanded { -1 } else { 2 },
                        #[watch]
                        set_ellipsize: if self.expanded {
                            pango::EllipsizeMode::None
                        } else {
                            pango::EllipsizeMode::End
                        },
                        #[watch]
                        set_label: &self.title,
                    },

                    gtk::Label {
                        add_css_class: "network-connection-detail",
                        set_xalign: 0.0,
                        set_ellipsize: pango::EllipsizeMode::End,
                        set_max_width_chars: 1,
                        #[watch]
                        set_label: &self.detail,
                    },
                },
            },

            gtk::Revealer {
                set_transition_type: gtk::RevealerTransitionType::SlideDown,
                #[watch]
                set_reveal_child: self.expanded,

                gtk::Box {
                    add_css_class: "breaking-news-preview",
                    set_orientation: gtk::Orientation::Vertical,

                    gtk::Label {
                        add_css_class: "breaking-news-excerpt",
                        set_visible: self.excerpt.is_some(),
                        set_xalign: 0.0,
                        set_wrap: true,
                        set_wrap_mode: pango::WrapMode::WordChar,
                        set_max_width_chars: 1,
                        set_label: self.excerpt.as_deref().unwrap_or_default(),
                    },

                    gtk::Box {
                        add_css_class: "breaking-news-preview-actions",
                        set_orientation: gtk::Orientation::Horizontal,

                        gtk::Button {
                            add_css_class: "breaking-news-action",
                            set_visible: self.link != self.comments,
                            set_cursor_from_name: Some("pointer"),
                            connect_clicked => NewsRowInput::OpenArticle,

                            gtk::Label {
                                set_label: &t!("dropdown-breaking-news-read-article"),
                            },
                        },

                        gtk::Button {
                            add_css_class: "breaking-news-action",
                            set_cursor_from_name: Some("pointer"),
                            connect_clicked => NewsRowInput::OpenComments,

                            gtk::Label {
                                set_label: &t!("dropdown-breaking-news-comments"),
                            },
                        },
                    },
                },
            },
        }
    }

    fn init_model(item: Self::Init, _index: &Self::Index, _sender: FactorySender<Self>) -> Self {
        let mut parts = Vec::new();
        if let Some(source) = &item.source {
            parts.push(source.clone());
        }
        if let Some(published) = item.published {
            parts.push(relative_time(published));
        }
        parts.push(format!("r/{}", item.subreddit));

        Self {
            title: item.title.clone(),
            detail: parts.join(" · "),
            link: item.link.clone(),
            comments: item.comments.clone(),
            excerpt: item.excerpt.clone(),
            expanded: false,
        }
    }

    fn update(&mut self, msg: NewsRowInput, sender: FactorySender<Self>) {
        match msg {
            NewsRowInput::ToggleExpanded => self.expanded = !self.expanded,
            NewsRowInput::OpenArticle => {
                let _ = sender.output(NewsRowOutput::Open(self.link.clone()));
            }
            NewsRowInput::OpenComments => {
                let _ = sender.output(NewsRowOutput::Open(self.comments.clone()));
            }
        }
    }

    fn init_widgets(
        &mut self,
        _index: &Self::Index,
        _root: Self::Root,
        _returned_widget: &<Self::ParentWidget as relm4::factory::FactoryView>::ReturnedWidget,
        sender: FactorySender<Self>,
    ) -> Self::Widgets {
        let widgets = view_output!();

        let click = gtk::GestureClick::new();
        let click_sender = sender.input_sender().clone();
        click.connect_released(move |gesture, _, _, _| {
            gesture.set_state(gtk::EventSequenceState::Claimed);
            click_sender.emit(NewsRowInput::ToggleExpanded);
        });
        widgets.row_body.add_controller(click);
        widgets.row_body.set_cursor_from_name(Some("pointer"));

        widgets
    }
}

fn relative_time(published: chrono::DateTime<Utc>) -> String {
    let elapsed = Utc::now() - published;

    if elapsed.num_minutes() < 1 {
        t!("dropdown-breaking-news-just-now")
    } else if elapsed.num_hours() < 1 {
        t!(
            "dropdown-breaking-news-minutes-ago",
            minutes = elapsed.num_minutes()
        )
    } else if elapsed.num_days() < 1 {
        t!(
            "dropdown-breaking-news-hours-ago",
            hours = elapsed.num_hours()
        )
    } else {
        t!("dropdown-breaking-news-days-ago", days = elapsed.num_days())
    }
}
