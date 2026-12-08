// SPDX-License-Identifier: GPL-3.0-or-later

use std::cell::{Cell, RefCell};
use std::rc::Rc;

use adw::prelude::*;
use gettextrs::gettext;
use gtk::gio;
use gtk::glib;

use crate::core::toolchain::{ADB_SERVER_PORT, Toolchain};
use crate::core::updates::{self, Check, Release};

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

    let update_row = adw::ActionRow::builder()
        .title(gettext("scrcpy and adb"))
        .subtitle(gettext("Check the official GitHub release"))
        .build();
    let update_button = gtk::Button::with_label(&gettext("Check for updates"));
    update_button.set_valign(gtk::Align::Center);
    update_row.add_suffix(&update_button);

    let update_hint = gtk::Label::builder()
        .label(gettext(
            "Downloads the official release into this app's data; restart Taoot to use it.",
        ))
        .xalign(0.0)
        .wrap(true)
        .margin_top(6)
        .margin_bottom(6)
        .margin_start(12)
        .margin_end(12)
        .build();
    update_hint.add_css_class("dim-label");

    let update_group = adw::PreferencesGroup::builder()
        .title(gettext("Updates"))
        .build();
    update_group.add(&update_row);
    update_group.add(&update_hint);
    page.add(&update_group);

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

    let release: Rc<RefCell<Option<Release>>> = Rc::new(RefCell::new(None));
    let busy = Rc::new(Cell::new(false));
    let update_button_for_click = update_button.clone();
    update_button.connect_clicked(move |_| {
        if busy.get() {
            return;
        }
        busy.set(true);
        update_button_for_click.set_sensitive(false);

        let available = release.borrow().clone();
        let banner = banner.clone();
        let button = update_button_for_click.clone();
        let row = update_row.clone();
        let release_slot = Rc::clone(&release);
        let busy_slot = Rc::clone(&busy);

        if let Some(release) = available {
            let version = release.version.clone();
            row.set_subtitle(&format!("Downloading scrcpy {version}..."));
            banner.set_title(&format!("Downloading scrcpy {version}..."));
            banner.set_revealed(true);
            glib::spawn_future_local(async move {
                let result = gio::spawn_blocking(move || updates::install(&release)).await;
                busy_slot.set(false);
                match result {
                    Ok(Ok(_)) => {
                        release_slot.borrow_mut().take();
                        button.set_label(&gettext("Updated; restart Taoot"));
                        row.set_subtitle(&format!(
                            "scrcpy {version} is installed; restart Taoot to use it"
                        ));
                        banner.set_title(&format!("scrcpy {version} installed; restart Taoot"));
                        banner.set_revealed(true);
                    }
                    Ok(Err(err)) => {
                        button.set_label(&gettext("Retry update"));
                        button.set_sensitive(true);
                        row.set_subtitle(&err);
                        banner.set_title(&err);
                        banner.set_revealed(true);
                    }
                    Err(_) => {
                        button.set_label(&gettext("Retry update"));
                        button.set_sensitive(true);
                        let text = gettext("The update stopped unexpectedly");
                        row.set_subtitle(&text);
                        banner.set_title(&text);
                        banner.set_revealed(true);
                    }
                }
            });
        } else {
            row.set_subtitle(&gettext("Checking..."));
            banner.set_title(&gettext("Checking the latest scrcpy release..."));
            banner.set_revealed(true);
            glib::spawn_future_local(async move {
                let result = gio::spawn_blocking(|| {
                    Toolchain::locate()
                        .map_err(|err| err.to_string())
                        .and_then(|toolchain| updates::check(&toolchain))
                })
                .await;
                busy_slot.set(false);
                match result {
                    Ok(Ok(Check::UpToDate { current })) => {
                        button.set_label(&gettext("Check for updates"));
                        button.set_sensitive(true);
                        row.set_subtitle(&format!("scrcpy {current} is up to date"));
                        banner.set_title(&format!("scrcpy {current} is up to date"));
                        banner.set_revealed(true);
                    }
                    Ok(Ok(Check::Available(release))) => {
                        let version = release.version.clone();
                        *release_slot.borrow_mut() = Some(release);
                        button.set_label(&format!("Update to {version}"));
                        button.set_sensitive(true);
                        row.set_subtitle(&format!("scrcpy {version} is available"));
                        banner.set_title(&format!("scrcpy {version} is available"));
                        banner.set_revealed(true);
                    }
                    Ok(Err(err)) => {
                        button.set_label(&gettext("Check for updates"));
                        button.set_sensitive(true);
                        row.set_subtitle(&err);
                        banner.set_title(&err);
                        banner.set_revealed(true);
                    }
                    Err(_) => {
                        button.set_label(&gettext("Check for updates"));
                        button.set_sensitive(true);
                        let text = gettext("The update check stopped unexpectedly");
                        row.set_subtitle(&text);
                        banner.set_title(&text);
                        banner.set_revealed(true);
                    }
                }
            });
        }
    });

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
