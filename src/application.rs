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
    app.set_accels_for_action("app.quit-taoot", &["<Control>q"]);
    app.set_accels_for_action("app.open", &["<Control>o"]);
    app.add_action(&background_open_action(&app));
    app.add_action(&background_quit_action(&app));

    app.connect_activate(|app| {
        // The window is hidden (not destroyed) when it runs in the background.
        if let Some(window) = app.windows().first() {
            window.present();
            app.withdraw_notification("background");
            return;
        }

        window::new(app).present();
    });

    app
}

/// Bring the hidden window back from the background notification.
fn background_open_action(app: &adw::Application) -> gio::SimpleAction {
    let action = gio::SimpleAction::new("open", None);
    let app = app.clone();
    action.connect_activate(move |_, _| {
        if let Some(window) = app.windows().first() {
            window.present();
        }
        app.withdraw_notification("background");
    });
    action
}

/// Fully quit from the background notification or the menu.
fn background_quit_action(app: &adw::Application) -> gio::SimpleAction {
    let action = gio::SimpleAction::new("quit-taoot", None);
    let app = app.clone();
    action.connect_activate(move |_, _| {
        app.withdraw_notification("background");
        app.quit();
    });
    action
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
                "Taoot is an unofficial GNOME front-end for scrcpy. \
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
