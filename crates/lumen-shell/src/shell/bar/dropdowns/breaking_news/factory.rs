use relm4::prelude::*;

use super::{BreakingNewsDropdown, messages::BreakingNewsDropdownInit};
use crate::shell::{
    bar::dropdowns::{DropdownFactory, DropdownInstance},
    services::ShellServices,
};

pub(crate) struct Factory;

impl DropdownFactory for Factory {
    fn create(services: &ShellServices) -> Option<DropdownInstance> {
        let init = BreakingNewsDropdownInit {
            news: services.breaking_news.clone(),
            config: services.config.clone(),
        };
        let controller = BreakingNewsDropdown::builder().launch(init).detach();

        let popover = controller.widget().clone();
        Some(DropdownInstance::new(popover, Box::new(controller)))
    }
}
