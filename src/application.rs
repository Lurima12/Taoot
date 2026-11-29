// SPDX-License-Identifier: GPL-3.0-or-later

use adw::prelude::*;
use gettextrs::gettext;
use gtk::gio;

use crate::config;
use crate::ui::dialogs::toolchain;
use crate::ui::window;

pub fn build() -> adw::Application {
    let app = adw::Application::builder()
        .application_id(config::APP_ID)
        .build();

    app.add_action(&about_action(&app));
    app.add_action(&toolchain_action(&app));

    app.connect_activate(|app| {
        if let Some(window) = app.active_window() {
            window.present();
            return;
        }

        window::new(app).present();
    });

    app
}

fn about_action(app: &adw::Application) -> gio::SimpleAction {
    let action = gio::SimpleAction::new("about", None);
    let app = app.clone();

    action.connect_activate(move |_, _| {
        let dialog = adw::AboutDialog::builder()
            .application_name(config::APP_NAME)
            .application_icon(config::APP_ID)
            .version(config::VERSION)
            .comments(gettext(
                "Tumbu is an unofficial GNOME front-end for scrcpy. \
                 Mirroring runs in scrcpy's own window.",
            ))
            .build();

        dialog.present(app.active_window().as_ref());
    });

    action
}

fn toolchain_action(app: &adw::Application) -> gio::SimpleAction {
    let action = gio::SimpleAction::new("toolchain", None);
    let app = app.clone();

    action.connect_activate(move |_, _| {
        if let Some(window) = app.active_window() {
            toolchain::present(&window);
        }
    });

    action
}
