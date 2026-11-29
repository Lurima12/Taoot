// SPDX-License-Identifier: GPL-3.0-or-later

mod application;
mod config;
mod core;
mod i18n;
mod ui;

use adw::prelude::*;

fn main() -> gtk::glib::ExitCode {
    i18n::init();

    let app = application::build();
    app.run()
}
