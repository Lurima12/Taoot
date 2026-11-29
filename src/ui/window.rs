// SPDX-License-Identifier: GPL-3.0-or-later

use adw::prelude::*;
use gettextrs::gettext;
use gtk::gio;

use crate::config;

pub fn new(app: &adw::Application) -> adw::ApplicationWindow {
    let settings = gio::Settings::new(config::APP_ID);

    let window = adw::ApplicationWindow::builder()
        .application(app)
        .title(config::APP_NAME)
        .default_width(settings.int("window-width"))
        .default_height(settings.int("window-height"))
        .build();

    let header = adw::HeaderBar::new();

    let menu = gio::Menu::new();
    menu.append(Some(&gettext("Toolchain…")), Some("app.toolchain"));
    menu.append(Some(&gettext("About Tumbu")), Some("app.about"));

    let menu_button = gtk::MenuButton::builder()
        .icon_name("open-menu-symbolic")
        .menu_model(&menu)
        .tooltip_text(gettext("Main Menu"))
        .build();
    header.pack_end(&menu_button);

    let status = adw::StatusPage::builder()
        .title(config::APP_NAME)
        .description(gettext(
            "Ready. Device support arrives in the next milestone.",
        ))
        .build();

    let toolbar = adw::ToolbarView::new();
    toolbar.add_top_bar(&header);
    toolbar.set_content(Some(&status));
    window.set_content(Some(&toolbar));

    let settings_for_close = settings.clone();
    window.connect_close_request(move |window| {
        let _ = settings_for_close.set_int("window-width", window.width());
        let _ = settings_for_close.set_int("window-height", window.height());
        gtk::glib::Propagation::Proceed
    });

    window
}
