// SPDX-License-Identifier: GPL-3.0-or-later

//! Drag-and-drop transfer queue (M7, CR-11).
//!
//! APKs install; files and folders are pushed to the destination. Items run
//! sequentially on a worker; the list shows one row per item.

use std::path::{Path, PathBuf};
use std::rc::Rc;
use std::time::Duration;

use adw::prelude::*;
use gettextrs::gettext;
use gtk::{gio, glib};

use crate::core::adb::Device;
use crate::core::toolchain::Toolchain;
use crate::core::transfer::{self, InstallFlags, TransferKind};
use crate::ui::widgets::device_mockup::TransferStatus;

pub fn present(
    parent: &impl IsA<gtk::Widget>,
    toolchain: Option<Toolchain>,
    device: Device,
    paths: Vec<PathBuf>,
    on_status: Rc<dyn Fn(TransferStatus)>,
) -> Option<adw::Dialog> {
    if paths.is_empty() {
        return None;
    }

    let dialog = adw::Dialog::builder()
        .title(gettext("Transfers"))
        .content_width(560)
        .content_height(640)
        .build();

    let header = adw::HeaderBar::new();
    let close = gtk::Button::with_label(&gettext("Close"));
    let start = gtk::Button::with_label(&gettext("Start"));
    start.add_css_class("suggested-action");
    start.set_sensitive(toolchain.is_some());
    header.pack_start(&close);
    header.pack_end(&start);
    header.set_title_widget(Some(&adw::WindowTitle::new(
        &gettext("Transfers"),
        &device.name(),
    )));

    let banner = adw::Banner::new("");
    banner.set_revealed(false);
    if toolchain.is_none() {
        banner.set_title(&gettext("adb was not found"));
        banner.set_revealed(true);
    }

    let page = adw::PreferencesPage::new();

    let destination = adw::EntryRow::builder()
        .title(gettext("Copy files to"))
        .build();
    destination.set_text(transfer::DEFAULT_DESTINATION);
    destination.set_tooltip_text(Some(&gettext(
        "APKs ignore this; files and folders are copied here",
    )));

    let replace = switch_row(&gettext("Replace an existing app"), true);
    let downgrade = switch_row(&gettext("Allow version downgrade"), false);
    let grant = switch_row(&gettext("Grant runtime permissions"), false);
    let test = switch_row(&gettext("Install as a test package"), false);

    let apk_group = adw::PreferencesGroup::builder()
        .title(gettext("APK options"))
        .build();
    apk_group.add(&replace);
    apk_group.add(&downgrade);
    apk_group.add(&grant);
    apk_group.add(&test);

    let queue = gtk::ListBox::new();
    queue.add_css_class("boxed-list");
    let rows: Vec<adw::ActionRow> = paths
        .iter()
        .map(|path| {
            let row = adw::ActionRow::builder()
                .title(file_name(path))
                .subtitle(format!("{} · {}", kind_label(path), gettext("Waiting")))
                .subtitle_lines(3)
                .subtitle_selectable(true)
                .build();
            queue.append(&row);
            row
        })
        .collect();

    let queue_group = adw::PreferencesGroup::builder()
        .title(gettext("Queue"))
        .build();
    queue_group.add(&queue);

    let destination_group = adw::PreferencesGroup::builder()
        .title(gettext("Destination"))
        .build();
    destination_group.add(&destination);

    page.add(&destination_group);
    page.add(&apk_group);
    page.add(&queue_group);

    let toolbar = adw::ToolbarView::new();
    toolbar.add_top_bar(&header);
    toolbar.add_top_bar(&banner);
    toolbar.set_content(Some(&page));
    dialog.set_child(Some(&toolbar));

    let dialog_for_close = dialog.clone();
    close.connect_clicked(move |_| {
        dialog_for_close.close();
    });

    let start_for_click = start.clone();
    let dialog_for_start = dialog.clone();
    let destination_for_start = destination.clone();
    let replace_for_start = replace.clone();
    let downgrade_for_start = downgrade.clone();
    let grant_for_start = grant.clone();
    let test_for_start = test.clone();
    let banner_for_start = banner.clone();
    let device_for_start = device.clone();
    let paths_for_start = paths.clone();

    start.connect_clicked(move |_| {
        let Some(toolchain) = toolchain.clone() else {
            return;
        };

        let destination_text = destination_for_start.text().trim().to_owned();
        let destination_text = if destination_text.is_empty() {
            transfer::DEFAULT_DESTINATION.to_owned()
        } else {
            destination_text
        };
        let items = transfer::plan(&paths_for_start, &destination_text);
        let flags = InstallFlags {
            replace: replace_for_start.is_active(),
            downgrade: downgrade_for_start.is_active(),
            grant: grant_for_start.is_active(),
            test: test_for_start.is_active(),
        };

        start_for_click.set_sensitive(false);
        destination_for_start.set_sensitive(false);
        replace_for_start.set_sensitive(false);
        downgrade_for_start.set_sensitive(false);
        grant_for_start.set_sensitive(false);
        test_for_start.set_sensitive(false);
        banner_for_start.set_revealed(false);

        // CR-16: dismiss the queue at once; progress and outcome move to the
        // sidebar mockup. The queue stays alive for the "Show transfers" button.
        dialog_for_start.close();

        let serial = device_for_start.serial.clone();
        let rows = rows.clone();
        let banner = banner_for_start.clone();
        let device_name = device_for_start.name();
        let on_status = Rc::clone(&on_status);

        glib::spawn_future_local(async move {
            on_status(TransferStatus::Working);
            let mut failed = 0usize;

            for (index, item) in items.into_iter().enumerate() {
                let kind = kind_label(&item.source);
                let phase = match item.kind {
                    TransferKind::InstallApk => TransferStatus::InstallingApk,
                    TransferKind::Push => TransferStatus::SendingFiles,
                };
                on_status(phase);
                if let Some(row) = rows.get(index) {
                    row.set_subtitle(&format!("{kind} · {}", gettext("Working...")));
                }

                let task_toolchain = toolchain.clone();
                let task_serial = serial.clone();
                let task_item = item.clone();
                let result = gio::spawn_blocking(move || {
                    transfer::execute(&task_toolchain, &task_serial, &task_item, flags)
                })
                .await;

                if let Some(row) = rows.get(index) {
                    match result {
                        Ok(Ok(message)) => {
                            row.set_subtitle(&format!("{} · {kind}", short(&message)));
                            on_status(TransferStatus::Success);
                        }
                        Ok(Err(err)) => {
                            failed += 1;
                            row.set_subtitle(&format!("{kind} · {err}"));
                            add_retry(row, &toolchain, &serial, &item, flags, &banner, &on_status);
                            on_status(TransferStatus::Failure);
                        }
                        Err(_) => {
                            failed += 1;
                            row.set_subtitle(&format!(
                                "{kind} · {}",
                                gettext("The transfer stopped unexpectedly")
                            ));
                            add_retry(row, &toolchain, &serial, &item, flags, &banner, &on_status);
                            on_status(TransferStatus::Failure);
                        }
                    }
                }

                // Keep each phase on screen long enough to read it.
                glib::timeout_future(Duration::from_millis(900)).await;
            }

            on_status(TransferStatus::Finished);

            let text = if failed == 0 {
                format!("{} {device_name}", gettext("Finished:"))
            } else {
                format!(
                    "{failed} {}",
                    gettext("item(s) failed; see the queue for details")
                )
            };
            banner.set_title(&text);
            banner.set_revealed(true);
        });
    });

    dialog.present(Some(parent));
    Some(dialog)
}

fn file_name(path: &Path) -> String {
    path.file_name()
        .and_then(|name| name.to_str())
        .map(str::to_owned)
        .or_else(|| path.to_str().map(str::to_owned))
        .unwrap_or_else(|| "?".to_owned())
}

fn kind_label(path: &Path) -> String {
    if path.is_dir() {
        gettext("Folder")
    } else if transfer::classify(path) == TransferKind::InstallApk {
        gettext("APK")
    } else {
        gettext("File")
    }
}

fn switch_row(title: &str, active: bool) -> adw::SwitchRow {
    adw::SwitchRow::builder()
        .title(title)
        .active(active)
        .build()
}

/// Replace any previous Retry on a failed row with a fresh one that re-runs
/// only that item; on success the button is removed again.
fn add_retry(
    row: &adw::ActionRow,
    toolchain: &Toolchain,
    serial: &str,
    item: &transfer::TransferItem,
    flags: InstallFlags,
    banner: &adw::Banner,
    on_status: &Rc<dyn Fn(TransferStatus)>,
) {
    let kind = kind_label(&item.source);
    let mut sibling = row.first_child();
    while let Some(widget) = sibling {
        sibling = widget.next_sibling();
        if widget.is::<gtk::Button>() {
            row.remove(&widget);
        }
    }

    let button = gtk::Button::with_label(&gettext("Retry"));
    button.set_valign(gtk::Align::Center);
    button.add_css_class("flat");
    row.add_suffix(&button);

    let row = row.clone();
    let toolchain = toolchain.clone();
    let serial = serial.to_owned();
    let item = item.clone();
    let banner = banner.clone();
    let on_status = Rc::clone(on_status);

    button.connect_clicked(move |button| {
        button.set_sensitive(false);
        row.set_subtitle(&format!("{kind} · {}", gettext("Working...")));
        banner.set_revealed(false);

        let phase = match item.kind {
            TransferKind::InstallApk => TransferStatus::InstallingApk,
            TransferKind::Push => TransferStatus::SendingFiles,
        };
        on_status(phase);

        let toolchain = toolchain.clone();
        let serial = serial.clone();
        let item = item.clone();
        let row = row.clone();
        let banner = banner.clone();
        let kind = kind.clone();
        let button = button.clone();
        let on_status = Rc::clone(&on_status);

        glib::spawn_future_local(async move {
            let result =
                gio::spawn_blocking(move || transfer::execute(&toolchain, &serial, &item, flags))
                    .await;

            match result {
                Ok(Ok(message)) => {
                    row.set_subtitle(&format!("{} · {kind}", short(&message)));
                    row.remove(&button);
                    on_status(TransferStatus::Success);
                }
                Ok(Err(err)) => {
                    button.set_sensitive(true);
                    row.set_subtitle(&format!("{kind} · {err}"));
                    banner.set_title(&err);
                    banner.set_revealed(true);
                    on_status(TransferStatus::Failure);
                }
                Err(_) => {
                    button.set_sensitive(true);
                    let text = gettext("The transfer stopped unexpectedly");
                    row.set_subtitle(&format!("{kind} · {text}"));
                    banner.set_title(&text);
                    banner.set_revealed(true);
                    on_status(TransferStatus::Failure);
                }
            }
        });
    });
}

/// adb output can be a long multi-line dump; keep the row readable.
fn short(message: &str) -> String {
    let line = message.lines().next().unwrap_or(message).trim();
    if line.chars().count() > 120 {
        format!("{}…", line.chars().take(120).collect::<String>())
    } else {
        line.to_owned()
    }
}
