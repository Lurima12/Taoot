// SPDX-License-Identifier: GPL-3.0-or-later

use adw::prelude::*;
use gettextrs::gettext;
use gtk::gio;
use gtk::glib;

use crate::core::toolchain::{ADB_SERVER_PORT, Toolchain};

pub fn present(parent: &impl IsA<gtk::Widget>) {
    let dialog = adw::Dialog::builder()
        .title(gettext("Toolchain"))
        .content_width(520)
        .build();

    let header = adw::HeaderBar::new();
    let refresh_button = gtk::Button::builder()
        .icon_name("view-refresh-symbolic")
        .tooltip_text(gettext("Check again"))
        .build();
    header.pack_end(&refresh_button);

    let banner = adw::Banner::new("");
    banner.set_revealed(false);

    let group = adw::PreferencesGroup::builder()
        .title(gettext("Tools"))
        .build();

    let scrcpy_row = adw::ActionRow::builder().title("scrcpy").build();
    let adb_row = adw::ActionRow::builder().title("adb").build();
    let server_row = adw::ActionRow::builder().title("scrcpy-server").build();
    let port_row = adw::ActionRow::builder()
        .title(gettext("ADB server port"))
        .subtitle(ADB_SERVER_PORT.to_string())
        .build();
    group.add(&scrcpy_row);
    group.add(&adb_row);
    group.add(&server_row);
    group.add(&port_row);

    let page = adw::PreferencesPage::new();
    page.add(&group);

    // CR-14 is gone: the store replaces the bundled tools, so the dialog no
    // longer downloads a scrcpy release into the app data directory.
    let update_note = gtk::Label::builder()
        .label(gettext(
            "scrcpy and adb ship with Taoot; update the app to get a newer version.",
        ))
        .xalign(0.0)
        .wrap(true)
        .margin_top(6)
        .margin_bottom(6)
        .margin_start(12)
        .margin_end(12)
        .build();
    update_note.add_css_class("dim-label");
    let updates = adw::PreferencesGroup::builder()
        .title(gettext("Updates"))
        .build();
    updates.add(&update_note);
    page.add(&updates);

    let toolbar = adw::ToolbarView::new();
    toolbar.add_top_bar(&header);
    toolbar.add_top_bar(&banner);
    toolbar.set_content(Some(&page));
    dialog.set_child(Some(&toolbar));

    let scrcpy_for_button = scrcpy_row.clone();
    let adb_for_button = adb_row.clone();
    let server_for_button = server_row.clone();
    let banner_for_button = banner.clone();
    refresh_button.connect_clicked(move |_| {
        refresh(
            &scrcpy_for_button,
            &adb_for_button,
            &server_for_button,
            &banner_for_button,
        );
    });

    refresh(&scrcpy_row, &adb_row, &server_row, &banner);

    dialog.present(Some(parent));
}

fn refresh(
    scrcpy_row: &adw::ActionRow,
    adb_row: &adw::ActionRow,
    server_row: &adw::ActionRow,
    banner: &adw::Banner,
) {
    scrcpy_row.set_subtitle(&gettext("Checking…"));
    adb_row.set_subtitle(&gettext("Checking…"));
    server_row.set_subtitle(&gettext("Checking…"));
    banner.set_revealed(false);

    let scrcpy_row = scrcpy_row.clone();
    let adb_row = adb_row.clone();
    let server_row = server_row.clone();
    let banner = banner.clone();

    glib::spawn_future_local(async move {
        let result = gio::spawn_blocking(move || {
            Toolchain::locate().and_then(|toolchain| {
                let versions = toolchain.versions()?;
                Ok((toolchain, versions))
            })
        })
        .await
        .unwrap_or_else(|_| {
            Err(crate::core::toolchain::ToolchainError::Command(gettext(
                "The toolchain check stopped unexpectedly",
            )))
        });

        match result {
            Ok((toolchain, versions)) => {
                scrcpy_row.set_subtitle(&glib::markup_escape_text(&format!(
                    "{} — {}",
                    versions.scrcpy,
                    toolchain.scrcpy.display()
                )));
                adb_row.set_subtitle(&glib::markup_escape_text(&format!(
                    "{} — {}",
                    versions.adb,
                    toolchain.adb.display()
                )));
                server_row.set_subtitle(&glib::markup_escape_text(
                    &toolchain.server.display().to_string(),
                ));
            }
            Err(err) => {
                banner.set_title(&err.to_string());
                banner.set_revealed(true);
                scrcpy_row.set_subtitle(&gettext("Unavailable"));
                adb_row.set_subtitle(&gettext("Unavailable"));
                server_row.set_subtitle(&gettext("Unavailable"));
            }
        }
    });
}
