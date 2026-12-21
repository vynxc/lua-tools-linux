mod add;
mod builds;
mod downloads;
mod fixes;
mod home;
mod manage;
mod mode;
mod settings;
mod sources;
mod tools;

use gpui_kit::prelude::*;
use gpui_kit::*;

use super::AppView;
use crate::controller::Page;

impl AppView {
    pub fn render_page(&mut self, window: &mut Window, cx: &mut Context<Self>) -> AnyElement {
        match self.controller.page {
            Page::Home => self.page_home(window, cx),
            Page::Add => self.page_add(window, cx),
            Page::Manage => self.page_manage(window, cx),
            Page::Builds => self.page_builds(window, cx),
            Page::Tools => self.page_tools(window, cx),
            Page::Mode => self.page_mode(window, cx),
            Page::Fixes => self.page_fixes(window, cx),
            Page::Downloads => self.page_downloads(window, cx),
            Page::Settings => self.page_settings(window, cx),
            Page::Sources => self.page_sources(window, cx),
        }
    }
}
