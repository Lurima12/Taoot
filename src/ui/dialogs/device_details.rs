// SPDX-License-Identifier: GPL-3.0-or-later

//! "Device details" dialog (CR-5).
//!
//! The seven info groups moved here from the sidebar, so the sidebar keeps
//! only the mockup card. The dialog reuses the shared [`DeviceInfo`] loaded by
//! the card and can refresh it on demand.

use std::cell::{Cell, RefCell};
use std::rc::Rc;

use adw::prelude::*;
use gettextrs::gettext;
use gtk::gio;
use gtk::glib;

use crate::config;
use crate::core::adb::Device;
use crate::core::device_info::{self, BatteryStatus, DeviceInfo};
use crate::core::toolchain::Toolchain;
use crate::ui::devices::subtitle;

/// Expandable groups, in display order. The id is stored in GSettings.
const GROUPS: [&str; 7] = [
    "device", "system", "display", "hardware", "battery", "storage", "network",
];

pub fn present(
    parent: &impl IsA<gtk::Widget>,
    device: Device,
    toolchain: Option<Toolchain>,
    info: Rc<RefCell<Option<DeviceInfo>>>,
    on_info: Rc<dyn Fn()>,
) {
    let dialog = adw::Dialog::builder()
        .title(gettext("Device details"))
        .content_width(540)
        .content_height(640)
        .build();

    let header = adw::HeaderBar::new();
    let refresh = gtk::Button::builder()
        .icon_name("view-refresh-symbolic")
        .tooltip_text(gettext("Refresh"))
        .build();
    header.pack_end(&refresh);
    header.set_title_widget(Some(&adw::WindowTitle::new(
        &device.name(),
        &subtitle(&device),
    )));

    let page = adw::PreferencesPage::new();
    let group = Rc::new(RefCell::new(build_group(&device, info.borrow().as_ref())));
    page.add(&*group.borrow());

    let toolbar = adw::ToolbarView::new();
    toolbar.add_top_bar(&header);
    toolbar.set_content(Some(&page));
    dialog.set_child(Some(&toolbar));

    let generation = Rc::new(Cell::new(0u64));
    let load: Rc<dyn Fn()> = {
        let page = page.clone();
        let group = Rc::clone(&group);
        let device = device.clone();
        let toolchain = toolchain.clone();
        let info = Rc::clone(&info);
        let on_info = Rc::clone(&on_info);
        let refresh = refresh.clone();
        let generation = Rc::clone(&generation);

        Rc::new(move || {
            let Some(toolchain) = toolchain.clone() else {
                rerender(&page, &group, &device, None);
                refresh.set_sensitive(true);
                return;
            };

            generation.set(generation.get().wrapping_add(1));
            let token = generation.get();
            refresh.set_sensitive(false);

            let page = page.clone();
            let group = Rc::clone(&group);
            let device = device.clone();
            let info = Rc::clone(&info);
            let on_info = Rc::clone(&on_info);
            let refresh = refresh.clone();
            let generation = Rc::clone(&generation);
            let serial = device.serial.clone();

            glib::spawn_future_local(async move {
                let result =
                    gio::spawn_blocking(move || device_info::load(&toolchain, &serial)).await;
                if generation.get() != token {
                    return;
                }

                let parsed = result.unwrap_or_default();
                *info.borrow_mut() = Some(parsed.clone());
                (on_info)();
                rerender(&page, &group, &device, Some(&parsed));
                refresh.set_sensitive(true);
            });
        })
    };

    let load_for_button = Rc::clone(&load);
    refresh.connect_clicked(move |_| load_for_button());
    dialog.present(Some(parent));

    if info.borrow().is_none() {
        load();
    }
}

fn rerender(
    page: &adw::PreferencesPage,
    slot: &Rc<RefCell<adw::PreferencesGroup>>,
    device: &Device,
    info: Option<&DeviceInfo>,
) {
    let old = slot.borrow().clone();
    page.remove(&old);
    let new = build_group(device, info);
    page.add(&new);
    *slot.borrow_mut() = new;
}

fn build_group(device: &Device, info: Option<&DeviceInfo>) -> adw::PreferencesGroup {
    let group = adw::PreferencesGroup::new();
    let expanded = expanded_groups();

    for (id, title, rows) in group_rows(device, info) {
        let expander = adw::ExpanderRow::builder().title(title).build();

        for (label, value) in rows {
            let markup = glib::markup_escape_text(&value);
            let row = adw::ActionRow::builder()
                .title(label)
                .subtitle(markup.as_str())
                .subtitle_lines(2)
                .subtitle_selectable(true)
                .tooltip_text(value.as_str())
                .build();
            expander.add_row(&row);
        }

        expander.set_expanded(expanded.iter().any(|expanded| expanded == id));

        let id = id.to_owned();
        expander.connect_expanded_notify(move |row| {
            save_group(&id, row.is_expanded());
        });

        group.add(&expander);
    }

    group
}

/// One row: label and value, both already translated.
type InfoRow = (String, String);
/// One expander group: stable id, translated title and its rows.
type InfoGroup = (&'static str, String, Vec<InfoRow>);

fn group_rows(device: &Device, info: Option<&DeviceInfo>) -> Vec<InfoGroup> {
    let unavailable = gettext("Unavailable");
    let text = |value: Option<String>| -> String {
        value
            .filter(|value| !value.trim().is_empty())
            .unwrap_or_else(|| unavailable.clone())
    };
    let field = |pick: fn(&DeviceInfo) -> Option<String>| text(info.and_then(pick));

    let resolution = info
        .and_then(|info| info.resolution)
        .map(|(width, height)| format!("{width} × {height}"));
    let density = info
        .and_then(|info| info.density_dpi)
        .map(|dpi| format!("{dpi} dpi"));
    let refresh = info
        .and_then(|info| info.refresh_hz)
        .map(|hz| format!("{} Hz", hz.round() as u32));
    let ram = info
        .and_then(|info| info.ram_kib)
        .map(|kib| format!("{} MB", kib / 1024));
    let battery_level = info
        .and_then(|info| info.battery_level)
        .map(|level| format!("{level}%"));
    let battery_status = info
        .and_then(|info| info.battery_status)
        .map(battery_status_label);
    let battery_temperature = info
        .and_then(|info| info.battery_temperature_c)
        .map(|celsius| format!("{celsius:.1} °C"));
    let storage_used = info
        .and_then(|info| info.storage)
        .map(|(_, used)| format!("{:.1} GB", kib_to_gb(used)));
    let storage_total = info
        .and_then(|info| info.storage)
        .map(|(total, _)| format!("{:.1} GB", kib_to_gb(total)));

    let groups = vec![
        (
            "device",
            gettext("Device"),
            vec![
                (gettext("Model"), field(|info| info.model.clone())),
                (
                    gettext("Manufacturer"),
                    field(|info| info.manufacturer.clone()),
                ),
                (gettext("Serial"), device.serial.clone()),
            ],
        ),
        (
            "system",
            gettext("System"),
            vec![
                (
                    gettext("Android version"),
                    field(|info| info.android_version.clone()),
                ),
                (gettext("API level"), field(|info| info.api_level.clone())),
                (gettext("Build"), field(|info| info.build.clone())),
                (
                    gettext("Security patch"),
                    field(|info| info.security_patch.clone()),
                ),
            ],
        ),
        (
            "display",
            gettext("Display"),
            vec![
                (gettext("Resolution"), text(resolution)),
                (gettext("Density"), text(density)),
                (gettext("Refresh rate"), text(refresh)),
            ],
        ),
        (
            "hardware",
            gettext("Hardware"),
            vec![
                (gettext("CPU ABI"), field(|info| info.abi.clone())),
                (gettext("Memory"), text(ram)),
            ],
        ),
        (
            "battery",
            gettext("Battery"),
            vec![
                (gettext("Level"), text(battery_level)),
                (gettext("Status"), text(battery_status)),
                (gettext("Temperature"), text(battery_temperature)),
            ],
        ),
        (
            "storage",
            gettext("Storage"),
            vec![
                (gettext("Used"), text(storage_used)),
                (gettext("Total"), text(storage_total)),
            ],
        ),
        (
            "network",
            gettext("Network"),
            vec![
                (gettext("Connection"), connection_label(device)),
                (gettext("IP address"), field(|info| info.ip_address.clone())),
            ],
        ),
    ];

    debug_assert_eq!(groups.len(), GROUPS.len());
    groups
}

fn connection_label(device: &Device) -> String {
    if device.is_usb() {
        gettext("USB")
    } else {
        gettext("Wi-Fi")
    }
}

fn battery_status_label(status: BatteryStatus) -> String {
    match status {
        BatteryStatus::Charging => gettext("Charging"),
        BatteryStatus::Discharging => gettext("Discharging"),
        BatteryStatus::NotCharging => gettext("Not charging"),
        BatteryStatus::Full => gettext("Full"),
        BatteryStatus::Unknown => gettext("Unknown"),
    }
}

/// Convert `df` 1 KiB blocks to decimal gigabytes, as Android's Settings shows
/// storage.
fn kib_to_gb(kib: u64) -> f64 {
    kib as f64 * 1024.0 / 1_000_000_000.0
}

fn settings() -> gio::Settings {
    gio::Settings::new(config::APP_ID)
}

fn expanded_groups() -> Vec<String> {
    settings()
        .strv("expanded-groups")
        .iter()
        .map(|id| id.to_string())
        .collect()
}

fn save_group(id: &str, expanded: bool) {
    let settings = settings();
    let mut ids: Vec<String> = settings
        .strv("expanded-groups")
        .iter()
        .map(|id| id.to_string())
        .collect();

    if expanded {
        if !ids.iter().any(|saved| saved == id) {
            ids.push(id.to_owned());
        }
    } else {
        ids.retain(|saved| saved != id);
    }

    let _ = settings.set_strv("expanded-groups", ids);
}
