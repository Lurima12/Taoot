// SPDX-License-Identifier: GPL-3.0-or-later

//! Device mockup, caption and info groups for the sidebar (DESIGN S2).
//!
//! Info is loaded with blocking adb calls on a worker thread; the result comes
//! back through `glib::spawn_future_local`, so the GTK main loop stays free.
//! A generation counter drops results that belong to a device the user has
//! already switched away from.

use std::cell::{Cell, RefCell};
use std::rc::Rc;

use adw::prelude::*;
use gettextrs::gettext;
use gtk::gio;
use gtk::glib;

use crate::core::adb::{Device, DeviceState};
use crate::core::device_info::{self, BatteryStatus, DeviceInfo, FormFactor};
use crate::core::toolchain::Toolchain;
use crate::ui::widgets::device_mockup::DeviceMockup;

/// Expandable groups, in display order. The id is stored in GSettings.
const GROUPS: [&str; 7] = [
    "device", "system", "display", "hardware", "battery", "storage", "network",
];

#[derive(Clone)]
pub struct DeviceCard {
    root: gtk::Box,
    placeholder: gtk::Label,
    content: gtk::Box,
    mockup: DeviceMockup,
    name: gtk::Label,
    caption: gtk::Label,
    refresh: gtk::Button,
    groups: gtk::ListBox,
    settings: gio::Settings,
    toolchain: Option<Toolchain>,
    info: Rc<RefCell<Option<DeviceInfo>>>,
    on_info: Rc<dyn Fn()>,
    current: Rc<RefCell<Option<Device>>>,
    generation: Rc<Cell<u64>>,
}

impl DeviceCard {
    pub fn new(
        settings: &gio::Settings,
        toolchain: Option<Toolchain>,
        info: Rc<RefCell<Option<DeviceInfo>>>,
        on_info: Rc<dyn Fn()>,
    ) -> Self {
        let root = gtk::Box::new(gtk::Orientation::Vertical, 12);
        root.set_margin_top(12);
        root.set_margin_bottom(12);
        root.set_margin_start(12);
        root.set_margin_end(12);

        let placeholder = gtk::Label::builder()
            .label(gettext("No device selected"))
            .wrap(true)
            .justify(gtk::Justification::Center)
            .build();
        placeholder.add_css_class("dim-label");
        root.append(&placeholder);

        let content = gtk::Box::new(gtk::Orientation::Vertical, 8);
        content.set_visible(false);

        let mockup = DeviceMockup::new();
        content.append(mockup.widget());

        let name = gtk::Label::builder()
            .wrap(true)
            .justify(gtk::Justification::Center)
            .build();
        name.add_css_class("title-4");
        content.append(&name);

        let caption = gtk::Label::new(None);
        caption.add_css_class("dim-label");
        content.append(&caption);

        let refresh = gtk::Button::builder()
            .label(gettext("Refresh"))
            .icon_name("view-refresh-symbolic")
            .halign(gtk::Align::Center)
            .build();
        refresh.add_css_class("flat");
        content.append(&refresh);

        let groups = gtk::ListBox::builder()
            .selection_mode(gtk::SelectionMode::None)
            .build();
        groups.add_css_class("boxed-list");
        content.append(&groups);

        root.append(&content);

        let card = Self {
            root,
            placeholder,
            content,
            mockup,
            name,
            caption,
            refresh,
            groups,
            settings: settings.clone(),
            toolchain,
            info,
            on_info,
            current: Rc::new(RefCell::new(None)),
            generation: Rc::new(Cell::new(0)),
        };

        let card_for_refresh = card.clone();
        card.refresh
            .connect_clicked(move |_| card_for_refresh.reload());

        card
    }

    pub fn widget(&self) -> &gtk::Box {
        &self.root
    }

    /// Show a device or, for `None` and non-ready states, a placeholder.
    pub fn show(&self, device: Option<Device>) {
        self.generation.set(self.generation.get().wrapping_add(1));
        let previous = self
            .current
            .borrow()
            .as_ref()
            .map(|device| device.serial.clone());
        let same_ready = device.as_ref().is_some_and(|device| {
            device.state.is_ready() && previous.as_deref() == Some(device.serial.as_str())
        });
        *self.current.borrow_mut() = device.clone();

        let Some(device) = device else {
            self.set_placeholder(&gettext("No device selected"));
            return;
        };

        match device.state {
            DeviceState::Ready => {
                if !same_ready {
                    self.clear_info();
                }
                self.placeholder.set_visible(false);
                self.content.set_visible(true);
                self.name.set_label(&device.name());
                self.caption.set_label(&format!(
                    "{} · {}",
                    connection_label(&device),
                    gettext("Loading…")
                ));
                self.mockup.set_form_factor(FormFactor::Phone);
                self.mockup
                    .set_description(&mockup_description(FormFactor::Phone, &device));
                self.render_groups(None, true);
                self.start_load();
            }
            DeviceState::Unauthorized => {
                self.set_placeholder(&gettext("Allow USB debugging on the phone"));
            }
            DeviceState::Offline => self.set_placeholder(&gettext("Device offline")),
            DeviceState::Other(raw) => self.set_placeholder(&raw),
        }
    }

    fn reload(&self) {
        self.generation.set(self.generation.get().wrapping_add(1));
        self.start_load();
    }

    fn start_load(&self) {
        let Some(device) = self.current.borrow().clone() else {
            return;
        };
        if !device.state.is_ready() {
            return;
        }

        let Some(toolchain) = self.toolchain.clone() else {
            self.clear_info();
            self.refresh.set_sensitive(true);
            self.caption.set_label(&format!(
                "{} · {}",
                connection_label(&device),
                gettext("Unavailable")
            ));
            self.render_groups(None, false);
            return;
        };

        let token = self.generation.get();
        let serial = device.serial.clone();
        self.refresh.set_sensitive(false);

        let card = self.clone();
        glib::spawn_future_local(async move {
            let result = gio::spawn_blocking(move || device_info::load(&toolchain, &serial)).await;

            if card.generation.get() != token {
                return;
            }

            let Some(current) = card.current.borrow().clone() else {
                return;
            };

            let info = result.unwrap_or_default();
            *card.info.borrow_mut() = Some(info.clone());
            (card.on_info)();
            card.refresh.set_sensitive(true);
            card.mockup.set_form_factor(info.form_factor);
            card.mockup
                .set_description(&mockup_description(info.form_factor, &current));
            card.name.set_label(&current.name());
            card.caption.set_label(&caption_text(&current, &info));
            card.render_groups(Some(&info), false);
        });
    }

    fn set_placeholder(&self, text: &str) {
        self.clear_info();
        self.placeholder.set_label(text);
        self.placeholder.set_visible(true);
        self.content.set_visible(false);
    }

    fn clear_info(&self) {
        let had_info = self.info.borrow_mut().take().is_some();
        if had_info {
            (self.on_info)();
        }
    }

    fn render_groups(&self, info: Option<&DeviceInfo>, loading: bool) {
        while let Some(row) = self.groups.row_at_index(0) {
            self.groups.remove(&row);
        }

        let Some(device) = self.current.borrow().clone() else {
            return;
        };

        let expanded: Vec<String> = self
            .settings
            .strv("expanded-groups")
            .iter()
            .map(|id| id.to_string())
            .collect();

        for (id, title, rows) in group_rows(&device, info, loading) {
            let expander = adw::ExpanderRow::builder().title(title).build();

            for (label, value) in rows {
                let row = adw::ActionRow::builder()
                    .title(label)
                    .subtitle(&value)
                    .subtitle_lines(2)
                    .subtitle_selectable(true)
                    .tooltip_text(&value)
                    .build();
                expander.add_row(&row);
            }

            expander.set_expanded(expanded.iter().any(|expanded| expanded == id));

            let settings = self.settings.clone();
            let id = id.to_owned();
            expander.connect_expanded_notify(move |row| {
                save_group(&settings, &id, row.is_expanded());
            });

            self.groups.append(&expander);
        }
    }
}

/// One row: label and value, both already translated.
type InfoRow = (String, String);
/// One expander group: stable id, translated title and its rows.
type InfoGroup = (&'static str, String, Vec<InfoRow>);

fn group_rows(device: &Device, info: Option<&DeviceInfo>, loading: bool) -> Vec<InfoGroup> {
    let unavailable = if loading {
        gettext("Loading…")
    } else {
        gettext("Unavailable")
    };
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

fn caption_text(device: &Device, info: &DeviceInfo) -> String {
    let connection = connection_label(device);

    match info.battery_level {
        Some(level) => format!("{connection} · {level}%"),
        None => connection,
    }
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

fn form_factor_label(form_factor: FormFactor) -> String {
    match form_factor {
        FormFactor::Phone => gettext("Phone"),
        FormFactor::Tablet => gettext("Tablet"),
    }
}

fn mockup_description(form_factor: FormFactor, device: &Device) -> String {
    format!(
        "{} · {} · {}",
        form_factor_label(form_factor),
        device.name(),
        connection_label(device)
    )
}

/// Convert `df` 1 KiB blocks to decimal gigabytes, as Android's Settings shows
/// storage.
fn kib_to_gb(kib: u64) -> f64 {
    kib as f64 * 1024.0 / 1_000_000_000.0
}

fn save_group(settings: &gio::Settings, id: &str, expanded: bool) {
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
