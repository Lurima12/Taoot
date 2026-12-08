// SPDX-License-Identifier: GPL-3.0-or-later

//! Plugins & Advanced (M11, CR-18).
//!
//! One switch per companion plugin. Every change is persisted immediately;
//! the callback lets the sidebar and the Phone tab re-render, so switching a
//! plugin off stops showing its data instead of merely hiding a row.

use std::cell::RefCell;
use std::rc::Rc;

use adw::prelude::*;
use gettextrs::gettext;

use crate::core::plugins::{Plugin, Plugins};

pub fn present(
    parent: &impl IsA<gtk::Widget>,
    plugins: Rc<RefCell<Plugins>>,
    on_changed: Rc<dyn Fn()>,
) {
    let dialog = adw::Dialog::builder()
        .title(gettext("Plugins & Advanced"))
        .content_width(560)
        .content_height(680)
        .build();

    let header = adw::HeaderBar::new();
    header.set_title_widget(Some(&adw::WindowTitle::new(
        &gettext("Plugins & Advanced"),
        &gettext("Companion features"),
    )));

    let page = adw::PreferencesPage::new();
    page.set_margin_top(12);
    page.set_margin_bottom(12);
    page.set_margin_start(12);
    page.set_margin_end(12);

    let group = adw::PreferencesGroup::builder()
        .title(gettext("Plugins"))
        .description(gettext(
            "Switching a plugin off stops its work. Battery, connection and notifications also work over USB; the rest start with the companion link.",
        ))
        .build();

    for (plugin, title, description) in rows() {
        let row = adw::SwitchRow::builder()
            .title(title)
            .subtitle(description)
            .active(plugins.borrow().is_enabled(plugin))
            .build();

        let plugins_for_row = Rc::clone(&plugins);
        let on_changed_for_row = Rc::clone(&on_changed);
        row.connect_active_notify(move |row| {
            let enabled = row.is_active();
            let mut model = plugins_for_row.borrow_mut();
            if model.is_enabled(plugin) == enabled {
                return;
            }
            model.set_enabled(plugin, enabled);
            model.save();
            drop(model);
            on_changed_for_row();
        });

        group.add(&row);
    }

    page.add(&group);

    let toolbar = adw::ToolbarView::new();
    toolbar.add_top_bar(&header);
    toolbar.set_content(Some(&page));
    dialog.set_child(Some(&toolbar));
    dialog.present(Some(parent));
}

fn rows() -> Vec<(Plugin, String, String)> {
    vec![
        (
            Plugin::Battery,
            gettext("Battery"),
            gettext("Battery level and charging state"),
        ),
        (
            Plugin::Connectivity,
            gettext("Connection"),
            gettext("Wi-Fi and cellular signal"),
        ),
        (
            Plugin::Notifications,
            gettext("Notifications"),
            gettext("Mirror notifications; dismissing them needs the link"),
        ),
        (
            Plugin::Clipboard,
            gettext("Clipboard"),
            gettext("Two-way text clipboard"),
        ),
        (
            Plugin::Telephony,
            gettext("Telephony"),
            gettext("Call state and ringer mute"),
        ),
        (
            Plugin::Commands,
            gettext("Commands"),
            gettext("Run predefined commands on the phone"),
        ),
        (
            Plugin::Messages,
            gettext("Messages"),
            gettext("Read and send SMS"),
        ),
        (
            Plugin::Share,
            gettext("Share files"),
            gettext("Send files to the phone over the companion link"),
        ),
        (
            Plugin::FindPhone,
            gettext("Find phone"),
            gettext("Ring the phone from the sidebar"),
        ),
        (
            Plugin::RemoteInput,
            gettext("Remote input"),
            gettext("Use the phone as a trackpad and keyboard"),
        ),
        (
            Plugin::Presentation,
            gettext("Presentation"),
            gettext(
                "Move the pointer with the phone's presenter; shares the Remote input permission",
            ),
        ),
        (
            Plugin::Multimedia,
            gettext("Multimedia"),
            gettext("Control this computer's media players from the phone"),
        ),
    ]
}
