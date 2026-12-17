// SPDX-License-Identifier: GPL-3.0-or-later

mod application;
mod config;
mod core;
mod i18n;
mod ui;

use adw::prelude::*;

fn main() -> gtk::glib::ExitCode {
    i18n::init();

    let launch = application::parse_args(std::env::args_os());
    let app = application::build(launch.hidden);

    // CR-43: `--hidden` is used by the autostart entry. If Taoot is already
    // running, exit without forwarding activation so the window never pops up.
    if launch.hidden {
        match app.register(None::<&gtk::gio::Cancellable>) {
            Ok(()) if app.is_remote() => return gtk::glib::ExitCode::SUCCESS,
            Ok(()) => {}
            Err(error) => {
                eprintln!("taoot: {error}");
                return gtk::glib::ExitCode::FAILURE;
            }
        }
    }

    app.run_with_args_os(&launch.args)
}
