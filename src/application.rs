// SPDX-License-Identifier: GPL-3.0-or-later

use std::cell::Cell;
use std::ffi::OsString;
use std::rc::Rc;

use adw::prelude::*;
use gettextrs::gettext;
use gtk::gio;

use crate::config;
use crate::ui::dialogs::toolchain;
use crate::ui::window;

/// Arguments for Taoot's own startup handling. `--hidden` is consumed here
/// instead of by GApplication because a hidden launch must not activate an
/// already-running instance. Everything else is forwarded to GApplication.
#[derive(Debug, PartialEq, Eq)]
pub struct LaunchArgs {
    pub hidden: bool,
    pub args: Vec<OsString>,
}

pub fn parse_args<I>(args: I) -> LaunchArgs
where
    I: IntoIterator<Item = OsString>,
{
    let mut hidden = false;
    let mut forwarded = Vec::new();
    let mut options = true;
    for arg in args {
        if options {
            if arg == "--" {
                options = false;
                forwarded.push(arg);
                continue;
            }
            if arg == "--hidden" {
                hidden = true;
                continue;
            }
        }
        forwarded.push(arg);
    }
    LaunchArgs {
        hidden,
        args: forwarded,
    }
}

pub fn build(start_hidden: bool) -> adw::Application {
    let app = adw::Application::builder()
        .application_id(config::APP_ID)
        .build();

    app.add_action(&about_action(&app));
    app.add_action(&toolchain_action(&app));
    app.set_accels_for_action("app.quit-taoot", &["<Control>q"]);
    app.set_accels_for_action("app.open", &["<Control>o"]);
    app.add_action(&background_open_action(&app));
    app.add_action(&background_quit_action(&app));

    // CR-43: a hidden startup creates the window (and its companion link)
    // without presenting it. Later activations present that window normally.
    let startup_hidden = Rc::new(Cell::new(start_hidden));
    app.connect_activate(move |app| {
        // The window is hidden (not destroyed) when it runs in the background.
        if let Some(window) = app.windows().first() {
            window.present();
            app.withdraw_notification("background");
            return;
        }

        let window = window::new(app);
        if !startup_hidden.replace(false) {
            window.present();
        }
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

#[cfg(test)]
mod tests {
    use super::*;

    fn args(values: &[&str]) -> Vec<OsString> {
        values.iter().map(OsString::from).collect()
    }

    #[test]
    fn parses_hidden_without_forwarding_it() {
        let parsed = parse_args(args(&["taoot", "--hidden", "--foo"]));
        assert!(parsed.hidden);
        assert_eq!(parsed.args, args(&["taoot", "--foo"]));
    }

    #[test]
    fn keeps_arguments_after_double_dash() {
        let parsed = parse_args(args(&["taoot", "--", "--hidden"]));
        assert!(!parsed.hidden);
        assert_eq!(parsed.args, args(&["taoot", "--", "--hidden"]));
    }

    #[test]
    fn normal_launch_stays_unchanged() {
        let parsed = parse_args(args(&["taoot"]));
        assert!(!parsed.hidden);
        assert_eq!(parsed.args, args(&["taoot"]));
    }
}
