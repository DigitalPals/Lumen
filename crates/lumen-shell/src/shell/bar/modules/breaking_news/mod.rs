mod factory;
mod messages;
mod watchers;

use std::{rc::Rc, sync::Arc};

use gtk::prelude::*;
use lumen_config::{ConfigProperty, ConfigService, schemas::styling::CssToken};
use lumen_widgets::{
    prelude::{
        BarButton, BarButtonBehavior, BarButtonColors, BarButtonInit, BarButtonInput,
        BarButtonOutput,
    },
    utils::force_window_resize,
};
use relm4::prelude::*;

pub(crate) use self::{
    factory::Factory,
    messages::{BreakingNewsCmd, BreakingNewsInit, BreakingNewsMsg},
};
use crate::shell::bar::dropdowns::{self, DropdownRegistry};

pub(crate) struct BreakingNewsModule {
    bar_button: Controller<BarButton>,
    config: Arc<ConfigService>,
    dropdowns: Rc<DropdownRegistry>,
    visible: ConfigProperty<bool>,
}

/// Visibility follows the headline list, not the unread badge: opening the
/// dropdown resets the badge, and hiding on that would close the popover
/// the moment it opens. Only clearing (or an empty feed) hides the module.
fn compute_visibility(has_items: bool, hide_when_cleared: bool) -> bool {
    !hide_when_cleared || has_items
}

#[relm4::component(pub(crate))]
impl Component for BreakingNewsModule {
    type Init = BreakingNewsInit;
    type Input = BreakingNewsMsg;
    type Output = ();
    type CommandOutput = BreakingNewsCmd;

    view! {
        gtk::Box {
            add_css_class: "breaking-news",
            set_visible: model.visible.get(),

            #[local_ref]
            bar_button -> gtk::MenuButton {},
        }
    }

    fn init(
        init: Self::Init,
        _root: Self::Root,
        sender: ComponentSender<Self>,
    ) -> ComponentParts<Self> {
        let config = init.config.config();
        let news_config = &config.modules.breaking_news;

        let visible = ConfigProperty::new(compute_visibility(
            !init.news.items.get().is_empty(),
            news_config.hide_when_cleared.get(),
        ));

        let bar_button = BarButton::builder()
            .launch(BarButtonInit {
                icon: news_config.icon_name.get().clone(),
                label: String::from("0"),
                tooltip: None,
                colors: BarButtonColors {
                    icon_color: news_config.icon_color.clone(),
                    label_color: news_config.label_color.clone(),
                    icon_background: news_config.icon_bg_color.clone(),
                    button_background: news_config.button_bg_color.clone(),
                    border_color: news_config.border_color.clone(),
                    auto_icon_color: CssToken::Accent,
                },
                behavior: BarButtonBehavior {
                    label_max_chars: news_config.label_max_length.clone(),
                    show_icon: news_config.icon_show.clone(),
                    show_label: news_config.label_show.clone(),
                    show_border: news_config.border_show.clone(),
                    visible: visible.clone(),
                },
                settings: init.settings,
            })
            .forward(sender.input_sender(), |output| match output {
                BarButtonOutput::LeftClick => BreakingNewsMsg::LeftClick,
                BarButtonOutput::RightClick => BreakingNewsMsg::RightClick,
                BarButtonOutput::MiddleClick => BreakingNewsMsg::MiddleClick,
                BarButtonOutput::ScrollUp => BreakingNewsMsg::ScrollUp,
                BarButtonOutput::ScrollDown => BreakingNewsMsg::ScrollDown,
            });

        watchers::spawn_watchers(&sender, news_config, &init.news);

        let model = Self {
            bar_button,
            config: init.config,
            dropdowns: init.dropdowns,
            visible,
        };
        let bar_button = model.bar_button.widget();
        let widgets = view_output!();

        ComponentParts { model, widgets }
    }

    fn update(&mut self, msg: Self::Input, _sender: ComponentSender<Self>, _root: &Self::Root) {
        let news = &self.config.config().modules.breaking_news;

        let action = match msg {
            BreakingNewsMsg::LeftClick => news.left_click.get(),
            BreakingNewsMsg::RightClick => news.right_click.get(),
            BreakingNewsMsg::MiddleClick => news.middle_click.get(),
            BreakingNewsMsg::ScrollUp => news.scroll_up.get(),
            BreakingNewsMsg::ScrollDown => news.scroll_down.get(),
        };

        dropdowns::dispatch_click(&action, &self.dropdowns, &self.bar_button);
    }

    fn update_cmd(
        &mut self,
        msg: BreakingNewsCmd,
        _sender: ComponentSender<Self>,
        root: &Self::Root,
    ) {
        match msg {
            BreakingNewsCmd::UpdateLabel(label) => {
                self.bar_button.emit(BarButtonInput::SetLabel(label));
                force_window_resize(root);
            }
            BreakingNewsCmd::UpdateIcon(icon) => {
                self.bar_button.emit(BarButtonInput::SetIcon(icon));
            }
            BreakingNewsCmd::UpdateVisible(visible) => {
                self.visible.set(visible);
                root.set_visible(visible);
                force_window_resize(root);
            }
        }
    }
}
