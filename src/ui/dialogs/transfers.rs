// SPDX-License-Identifier: GPL-3.0-or-later

//! Transfer queue (M7, CR-11, CR-21).
//!
//! Two routes, chosen per item and automatically:
//! * **USB** — `adb install` for APKs, `adb push` for files and folders.
//! * **Companion link (Wi-Fi)** — the KDE Connect share plugin; the phone
//!   saves the file itself (usually in Downloads) and the desktop cannot pick
//!   a folder. APKs sent this way are not installed.
//!
//! A folder, and an APK when adb is unavailable, say why instead of pretending.

use std::path::{Path, PathBuf};
use std::rc::Rc;
use std::time::Duration;

use adw::prelude::*;
use gettextrs::gettext;
use gtk::{gio, glib};

use crate::core::adb::{Device, DeviceState};
use crate::core::kdeconnect::link::Link;
use crate::core::kdeconnect::share::ShareUpdate;
use crate::core::toolchain::Toolchain;
use crate::core::transfer::{self, InstallFlags, TransferKind};
use crate::ui::widgets::device_mockup::TransferStatus;

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum Route {
    Adb,
    Share,
}

pub fn present(
    parent: &impl IsA<gtk::Widget>,
    toolchain: Option<Toolchain>,
    device: Option<Device>,
    link: Option<Rc<Link>>,
    paths: Vec<PathBuf>,
    on_status: Rc<dyn Fn(TransferStatus)>,
) -> Option<adw::Dialog> {
    if paths.is_empty() {
        return None;
    }

    let device_name = device
        .as_ref()
        .map(Device::name)
        .unwrap_or_else(|| gettext("Companion link"));

    let dialog = adw::Dialog::builder()
        .title(gettext("Transfers"))
        .content_width(560)
        .content_height(640)
        .build();

    let header = adw::HeaderBar::new();
    let close = gtk::Button::with_label(&gettext("Close"));
    let start = gtk::Button::with_label(&gettext("Start"));
    start.add_css_class("suggested-action");
    start.set_sensitive(toolchain.is_some() || link.is_some());
    header.pack_start(&close);
    header.pack_end(&start);
    header.set_title_widget(Some(&adw::WindowTitle::new(
        &gettext("Transfers"),
        &device_name,
    )));

    let banner = adw::Banner::new("");
    banner.set_revealed(false);
    if device.is_none() && link.is_none() {
        banner.set_title(&gettext(
            "Connect a phone over USB or open the companion link first.",
        ));
        banner.set_revealed(true);
    } else if toolchain.is_none() {
        banner.set_title(&gettext(
            "adb was not found; transfers use the companion link.",
        ));
        banner.set_revealed(true);
    }

    let page = adw::PreferencesPage::new();

    let destination = adw::EntryRow::builder()
        .title(gettext("Copy files to"))
        .build();
    destination.set_text(transfer::DEFAULT_DESTINATION);
    destination.set_tooltip_text(Some(&gettext(
        "APKs ignore this; files and folders are copied here over adb",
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
    destination_group.set_visible(device.is_some());
    if device.is_none() {
        destination_group.set_description(Some(&gettext(
            "Wi-Fi transfers land in the phone's Downloads folder; the phone decides the exact place.",
        )));
    }

    page.add(&destination_group);
    page.add(&apk_group);
    page.add(&queue_group);

    let share_note = adw::PreferencesGroup::builder()
        .title(gettext("Wi-Fi route"))
        .description(gettext(
            "USB uses adb. Without USB, files go through the companion link: the phone saves them itself and an APK is only delivered to Downloads, not installed. Folders still need adb.",
        ))
        .build();
    share_note.set_visible(link.is_some() || device.is_none());
    page.add(&share_note);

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
    let link_for_start = link.clone();
    let paths_for_start = paths.clone();
    let rows_for_start = rows.clone();

    start.connect_clicked(move |_| {
        let connected = link_for_start.as_ref().is_some_and(|link| link.connected());
        if device_for_start.is_none() && !connected {
            banner_for_start.set_title(&gettext(
                "Connect a phone over USB or open the companion link first.",
            ));
            banner_for_start.set_revealed(true);
            return;
        }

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

        let toolchain = toolchain.clone();
        let device = device_for_start.clone();
        let link = link_for_start.clone();
        let banner = banner_for_start.clone();
        let rows = rows_for_start.clone();
        let on_status = Rc::clone(&on_status);
        let device_name = device_name.clone();

        glib::spawn_future_local(async move {
            on_status(TransferStatus::Working);
            let mut failed = 0usize;

            for (index, item) in items.into_iter().enumerate() {
                let row = rows.get(index).cloned();
                let Some(row) = row else {
                    continue;
                };
                let ok = run_item(
                    row,
                    item,
                    flags,
                    toolchain.clone(),
                    device.clone(),
                    link.clone(),
                    banner.clone(),
                    Rc::clone(&on_status),
                )
                .await;
                if !ok {
                    failed += 1;
                }
                // Keep each outcome readable on the mockup.
                glib::timeout_future(Duration::from_millis(500)).await;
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

fn choose_route(
    item: &transfer::TransferItem,
    device: Option<&Device>,
    link: Option<&Rc<Link>>,
) -> Route {
    let adb = device.is_some();
    let usb = device.is_some_and(|device| device.usb.is_some());
    let share = link.is_some_and(|link| link.connected());

    match item.kind {
        // An APK needs adb to install. Without any adb device the share
        // plugin can still deliver the file, but the phone must install it.
        TransferKind::InstallApk => {
            if adb {
                Route::Adb
            } else {
                Route::Share
            }
        }
        // USB first; otherwise the Wi-Fi link, then wireless adb as a last
        // resort (for example when the companion link is down).
        TransferKind::Push => {
            if usb || !share {
                Route::Adb
            } else {
                Route::Share
            }
        }
    }
}

#[allow(clippy::too_many_arguments)]
async fn run_item(
    row: adw::ActionRow,
    item: transfer::TransferItem,
    flags: InstallFlags,
    toolchain: Option<Toolchain>,
    device: Option<Device>,
    link: Option<Rc<Link>>,
    banner: adw::Banner,
    on_status: Rc<dyn Fn(TransferStatus)>,
) -> bool {
    let kind = kind_label(&item.source);
    let route = choose_route(&item, device.as_ref(), link.as_ref());

    if route == Route::Share {
        if item.source.is_dir() {
            return failed(
                &row,
                &kind,
                &gettext("Folders need USB or wireless adb."),
                &banner,
                &item,
                flags,
                &toolchain,
                &device,
                &link,
                &on_status,
            );
        }
        let Some(share_link) = link.clone() else {
            return failed(
                &row,
                &kind,
                &gettext("Connect the phone over the companion link first."),
                &banner,
                &item,
                flags,
                &toolchain,
                &device,
                &link,
                &on_status,
            );
        };

        on_status(TransferStatus::SendingFiles);
        row.set_subtitle(&format!(
            "{} · {}",
            gettext("Wi-Fi"),
            gettext("Waiting for the phone…")
        ));

        let (sender, receiver) = async_channel::unbounded::<ShareUpdate>();
        let shared = share_link.share_files(vec![item.source.clone()], sender.clone());
        drop(sender);

        if let Err(message) = shared {
            return failed(
                &row, &kind, &message, &banner, &item, flags, &toolchain, &device, &link,
                &on_status,
            );
        }

        let mut delivered = false;
        let mut failure: Option<String> = None;
        while let Ok(update) = receiver.recv().await {
            match update {
                ShareUpdate::Started { total, .. } => {
                    row.set_subtitle(&format!(
                        "{} · {}",
                        gettext("Wi-Fi"),
                        if total == 0 {
                            gettext("Sending an empty file…")
                        } else {
                            gettext("Sending…")
                        }
                    ));
                }
                ShareUpdate::Progress { sent, total, .. } => {
                    let percent = sent
                        .saturating_mul(100)
                        .checked_div(total)
                        .unwrap_or(0)
                        .min(100);
                    row.set_subtitle(&format!("{} · {percent}%", gettext("Wi-Fi")));
                }
                ShareUpdate::Sent { .. } => delivered = true,
                ShareUpdate::Failed { message, .. } => failure = Some(message),
                ShareUpdate::Finished { .. } => break,
            }
        }

        if let Some(message) = failure {
            return failed(
                &row, &kind, &message, &banner, &item, flags, &toolchain, &device, &link,
                &on_status,
            );
        }
        if !delivered {
            return failed(
                &row,
                &kind,
                &gettext("The phone did not take the file."),
                &banner,
                &item,
                flags,
                &toolchain,
                &device,
                &link,
                &on_status,
            );
        }

        let text = if item.kind == TransferKind::InstallApk {
            gettext("Wi-Fi · saved to Downloads; open it on the phone to install")
        } else {
            gettext("Wi-Fi · sent to the phone's Downloads")
        };
        row.set_subtitle(&format!("{kind} · {text}"));
        on_status(TransferStatus::Success);
        return true;
    }

    // --- adb route -------------------------------------------------------
    if device
        .as_ref()
        .is_none_or(|device| device.state != DeviceState::Ready)
    {
        return failed(
            &row,
            &kind,
            &gettext("Connect a phone over USB or set up wireless adb."),
            &banner,
            &item,
            flags,
            &toolchain,
            &device,
            &link,
            &on_status,
        );
    }
    let Some(toolchain_for_task) = toolchain.clone() else {
        return failed(
            &row,
            &kind,
            &gettext("adb was not found. Connect over the companion link instead."),
            &banner,
            &item,
            flags,
            &toolchain,
            &device,
            &link,
            &on_status,
        );
    };
    let Some(serial) = device.as_ref().map(|device| device.serial.clone()) else {
        return false;
    };

    let phase = match item.kind {
        TransferKind::InstallApk => TransferStatus::InstallingApk,
        TransferKind::Push => TransferStatus::SendingFiles,
    };
    on_status(phase);
    row.set_subtitle(&format!("{kind} · {}", gettext("Working...")));

    let task_item = item.clone();
    let result = gio::spawn_blocking(move || {
        transfer::execute(&toolchain_for_task, &serial, &task_item, flags)
    })
    .await;

    match result {
        Ok(Ok(message)) => {
            row.set_subtitle(&format!("{} · {kind}", short(&message)));
            on_status(TransferStatus::Success);
            true
        }
        Ok(Err(error)) => failed(
            &row, &kind, &error, &banner, &item, flags, &toolchain, &device, &link, &on_status,
        ),
        Err(_) => failed(
            &row,
            &kind,
            &gettext("The transfer stopped unexpectedly"),
            &banner,
            &item,
            flags,
            &toolchain,
            &device,
            &link,
            &on_status,
        ),
    }
}

#[allow(clippy::too_many_arguments)]
fn failed(
    row: &adw::ActionRow,
    kind: &str,
    message: &str,
    banner: &adw::Banner,
    item: &transfer::TransferItem,
    flags: InstallFlags,
    toolchain: &Option<Toolchain>,
    device: &Option<Device>,
    link: &Option<Rc<Link>>,
    on_status: &Rc<dyn Fn(TransferStatus)>,
) -> bool {
    row.set_subtitle(&format!("{kind} · {message}"));
    banner.set_title(message);
    banner.set_revealed(true);
    on_status(TransferStatus::Failure);
    add_retry(
        row,
        item.clone(),
        flags,
        toolchain.clone(),
        device.clone(),
        link.clone(),
        banner.clone(),
        Rc::clone(on_status),
    );
    false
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
/// only that item through the same route chooser.
#[allow(clippy::too_many_arguments)]
fn add_retry(
    row: &adw::ActionRow,
    item: transfer::TransferItem,
    flags: InstallFlags,
    toolchain: Option<Toolchain>,
    device: Option<Device>,
    link: Option<Rc<Link>>,
    banner: adw::Banner,
    on_status: Rc<dyn Fn(TransferStatus)>,
) {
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
    let banner = banner.clone();
    button.connect_clicked(move |button| {
        let row = row.clone();
        let button = button.clone();
        row.remove(&button);
        banner.set_revealed(false);
        glib::spawn_future_local(run_item(
            row,
            item.clone(),
            flags,
            toolchain.clone(),
            device.clone(),
            link.clone(),
            banner.clone(),
            Rc::clone(&on_status),
        ));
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
