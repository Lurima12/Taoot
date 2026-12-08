// SPDX-License-Identifier: GPL-3.0-or-later

//! Remote input (M11): the phone as this computer's trackpad and keyboard.
//!
//! The switch asks `org.freedesktop.portal.RemoteDesktop` for pointer and
//! keyboard access; the phone's KDE Connect app then sends
//! `kdeconnect.mousepad.request` packets through the companion link. The
//! session lives in the Phone page and is stopped when the plugin goes off,
//! the link drops or the window closes.

use std::cell::Cell;
use std::rc::Rc;

use adw::prelude::*;
use gettextrs::gettext;
use gtk::glib;

use crate::core::remote_input::SessionStatus;
use crate::ui::pages::phone::PhonePage;

pub fn present(parent: &impl IsA<gtk::Widget>, phone: PhonePage) {
    let dialog = adw::Dialog::builder()
        .title(gettext("Remote input"))
        .content_width(560)
        .content_height(560)
        .build();

    let header = adw::HeaderBar::new();
    header.set_title_widget(Some(&adw::WindowTitle::new(
        &gettext("Remote input"),
        &gettext("Use the phone as a trackpad and keyboard"),
    )));

    let group = adw::PreferencesGroup::builder()
        .title(gettext("Remote input"))
        .description(gettext(
            "Open KDE Connect on the phone, open Remote input and use the touchpad or keyboard there. This computer asks for pointer and keyboard permission once through the RemoteDesktop portal.",
        ))
        .build();

    let available = phone.remote_input_available();
    let enable = adw::SwitchRow::builder()
        .title(gettext("Enable remote input"))
        .subtitle(if available {
            gettext("Asks for permission the first time")
        } else {
            gettext("Needs the Remote input plugin and a connected phone")
        })
        .active(phone.remote_input_active())
        .sensitive(available)
        .build();
    group.add(&enable);

    let status = adw::ActionRow::builder()
        .title(gettext("Status"))
        .subtitle(if phone.remote_input_active() {
            gettext("Active")
        } else {
            gettext("Off")
        })
        .build();
    group.add(&status);

    let note = adw::ActionRow::builder()
        .title(gettext("What works"))
        .subtitle(gettext(
            "Pointer motion, clicks, scrolling, typing and Presentation mode (the same permission is reused). Absolute pointer mode is not supported; the session ends when the link or the plugin does.",
        ))
        .subtitle_lines(3)
        .build();
    group.add(&note);

    let page = adw::PreferencesPage::new();
    page.set_margin_top(12);
    page.set_margin_bottom(12);
    page.set_margin_start(12);
    page.set_margin_end(12);
    page.add(&group);

    let toolbar = adw::ToolbarView::new();
    toolbar.add_top_bar(&header);
    toolbar.set_content(Some(&page));
    dialog.set_child(Some(&toolbar));

    // Reverting the switch after a failure must not call stop() again.
    let updating = Rc::new(Cell::new(false));

    enable.connect_notify_local(Some("active"), {
        let phone = phone.clone();
        let status = status.clone();
        let updating = Rc::clone(&updating);
        let enable_for_failure = enable.clone();
        move |row, _| {
            if updating.get() {
                return;
            }
            if row.is_active() {
                let (sender, receiver) = async_channel::unbounded::<SessionStatus>();
                if !phone.start_remote_input(sender) {
                    updating.set(true);
                    row.set_active(false);
                    updating.set(false);
                    status.set_subtitle(&gettext("The plugin is off or no phone is connected."));
                    return;
                }
                status.set_subtitle(&gettext("Waiting for permission…"));
                let status = status.clone();
                let enable = enable_for_failure.clone();
                let updating = Rc::clone(&updating);
                glib::spawn_future_local(async move {
                    while let Ok(update) = receiver.recv().await {
                        match update {
                            SessionStatus::Ready => {
                                status.set_subtitle(&gettext(
                                    "Active. Use Remote input in KDE Connect on the phone.",
                                ));
                            }
                            SessionStatus::Failed(message) => {
                                updating.set(true);
                                enable.set_active(false);
                                updating.set(false);
                                status.set_subtitle(&message);
                                break;
                            }
                            SessionStatus::Closed => {
                                if enable.is_active() {
                                    updating.set(true);
                                    enable.set_active(false);
                                    updating.set(false);
                                }
                                status.set_subtitle(&gettext("Session ended."));
                                break;
                            }
                        }
                    }
                });
            } else {
                phone.stop_remote_input();
                status.set_subtitle(&gettext("Off"));
            }
        }
    });

    dialog.present(Some(parent));
}
