// SPDX-License-Identifier: GPL-3.0-or-later

//! The adb console page (DESIGN S4). Console work is M8; M4 keeps the tab so
//! the view switcher has its final shape.

use gettextrs::gettext;

#[derive(Clone)]
pub struct TerminalPage {
    status: adw::StatusPage,
}

impl TerminalPage {
    pub fn new() -> Self {
        let status = adw::StatusPage::builder()
            .icon_name("utilities-terminal-symbolic")
            .title(gettext("Terminal"))
            .description(gettext(
                "The adb command console arrives in a later milestone.",
            ))
            .build();

        Self { status }
    }

    pub fn widget(&self) -> &adw::StatusPage {
        &self.status
    }
}
