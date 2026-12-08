// SPDX-License-Identifier: GPL-3.0-or-later

//! Sidebar device card: mockup, connection/battery caption and a Details
//! button (CR-5, CR-15). The seven info groups live in the "Device details"
//! dialog.

use std::cell::{Cell, RefCell};
use std::rc::Rc;

use adw::prelude::*;
use gettextrs::gettext;
use gtk::gio;
use gtk::glib;

use crate::core::adb::{Device, DeviceState};
use crate::core::device_info::{self, BatteryStatus, DeviceInfo, FormFactor};
use crate::core::live_info::{self, LiveInfo};
use crate::core::plugins::{Plugin, Plugins};
use crate::core::toolchain::Toolchain;
use crate::ui::state::SharedState;
use crate::ui::widgets::device_mockup::{DeviceMockup, TransferStatus};

#[derive(Clone)]
pub struct DeviceCard {
    root: gtk::Box,
    placeholder: gtk::Label,
    content: gtk::Box,
    transfers_button: gtk::Button,
    mockup: DeviceMockup,
    battery_icon: gtk::Image,
    battery_label: gtk::Label,
    notification_label: gtk::Label,
    ring: gtk::Button,
    signal_icon: gtk::Image,
    signal_label: gtk::Label,
    bluetooth_icon: gtk::Image,
    bluetooth_label: gtk::Label,
    wifi_icon: gtk::Image,
    wifi_label: gtk::Label,
    toolchain: Option<Toolchain>,
    info: Rc<RefCell<Option<DeviceInfo>>>,
    live: Rc<RefCell<Option<LiveInfo>>>,
    plugins: Rc<RefCell<Plugins>>,
    link_connected: Rc<Cell<bool>>,
    on_info: Rc<dyn Fn()>,
    on_live: Rc<dyn Fn()>,
    current: Rc<RefCell<Option<Device>>>,
    generation: Rc<Cell<u64>>,
    loading: Rc<Cell<bool>>,
    /// Content is showing from the companion link, without an adb device.
    link_only: Cell<bool>,
}

impl DeviceCard {
    pub fn new(
        toolchain: Option<Toolchain>,
        state: SharedState,
        on_info: Rc<dyn Fn()>,
        on_live: Rc<dyn Fn()>,
        on_show_transfers: Rc<dyn Fn()>,
    ) -> Self {
        let SharedState {
            info,
            live,
            plugins,
            link,
            link_connected,
        } = state;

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

        let battery_icon = gtk::Image::from_icon_name("battery-symbolic");
        let battery_label = gtk::Label::new(Some("—"));
        let notification_label = gtk::Label::new(Some("—"));
        let signal_icon = gtk::Image::from_icon_name("network-cellular-signal-none-symbolic");
        let signal_label = gtk::Label::new(Some("—"));
        let bluetooth_icon = gtk::Image::from_icon_name("bluetooth-symbolic");
        let bluetooth_label = gtk::Label::new(Some("—"));
        let wifi_icon = gtk::Image::from_icon_name("network-wireless-symbolic");
        let wifi_label = gtk::Label::new(Some("—"));
        let bell_icon = gtk::Image::from_icon_name("preferences-system-notifications-symbolic");
        bell_icon.set_pixel_size(16);
        bell_icon.set_tooltip_text(Some(&gettext("Active notifications")));

        let indicators = gtk::Box::new(gtk::Orientation::Vertical, 6);
        indicators.set_margin_start(2);
        indicators.set_margin_end(2);

        let row_one = indicator_row();
        row_one.append(&indicator(
            &battery_icon,
            &battery_label,
            &gettext("Battery"),
        ));

        let row_two = indicator_row();
        row_two.append(&indicator(&wifi_icon, &wifi_label, &gettext("Wi-Fi")));

        let row_three = indicator_row();
        row_three.append(&indicator(
            &signal_icon,
            &signal_label,
            &gettext("Cellular signal"),
        ));

        let row_four = indicator_row();
        row_four.append(&indicator(
            &bluetooth_icon,
            &bluetooth_label,
            &gettext("Bluetooth"),
        ));
        row_four.append(&bell_icon);
        row_four.append(&notification_label);

        indicators.append(&row_one);
        indicators.append(&row_two);
        indicators.append(&row_three);
        indicators.append(&row_four);
        content.append(&indicators);

        let ring = gtk::Button::builder()
            .icon_name("taoot-ring-symbolic")
            .tooltip_text(gettext("Ring"))
            .build();
        ring.add_css_class("flat");
        ring.set_sensitive(false);
        ring.update_property(&[gtk::accessible::Property::Label(&gettext("Ring"))]);
        ring.connect_clicked({
            let link = Rc::clone(&link);
            let plugins = Rc::clone(&plugins);
            move |_| {
                if !plugins.borrow().is_enabled(Plugin::FindPhone) {
                    return;
                }
                if let Some(link) = link.borrow().as_ref() {
                    link.ping();
                }
            }
        });
        let transfers_button = gtk::Button::with_label(&gettext("Show transfers"));
        transfers_button.set_halign(gtk::Align::Center);
        transfers_button.add_css_class("flat");
        transfers_button.set_visible(false);
        content.append(&transfers_button);
        transfers_button.connect_clicked({
            let on_show_transfers = Rc::clone(&on_show_transfers);
            move |_| on_show_transfers()
        });

        root.append(&content);

        let card = Self {
            root,
            placeholder,
            content,
            transfers_button,
            mockup,
            battery_icon,
            battery_label,
            notification_label,
            signal_icon,
            signal_label,
            bluetooth_icon,
            bluetooth_label,
            wifi_icon,
            wifi_label,
            toolchain,
            info,
            live,
            plugins,
            link_connected,
            ring,
            on_info,
            on_live,
            current: Rc::new(RefCell::new(None)),
            generation: Rc::new(Cell::new(0)),
            loading: Rc::new(Cell::new(false)),
            link_only: Cell::new(false),
        };

        // CR-17: refresh the live indicators while the card is on screen.
        let timer_card = card.clone();
        glib::timeout_add_seconds_local(5, move || {
            if timer_card.root.is_mapped() && !timer_card.loading.get() {
                if timer_card.current.borrow().is_none() {
                    if timer_card.link_connected.get() {
                        timer_card.show_link_only();
                    } else if timer_card.link_only.get() {
                        timer_card.link_only.set(false);
                        timer_card.set_placeholder(&gettext("No device selected"));
                    }
                } else {
                    timer_card.refresh_live();
                }
            }
            glib::ControlFlow::Continue
        });

        card
    }

    pub fn widget(&self) -> &gtk::Box {
        &self.root
    }

    /// The ring button lives next to the device switcher, outside this card.
    pub fn ring_widget(&self) -> &gtk::Button {
        &self.ring
    }

    /// Drive the mockup status illustration and its queue shortcut (CR-16).
    pub fn set_transfer_status(&self, status: TransferStatus) {
        self.mockup.set_transfer_status(status);
        self.transfers_button
            .set_visible(status != TransferStatus::Idle);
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

        let ready = device
            .as_ref()
            .is_some_and(|device| device.state.is_ready());
        if (!ready || !same_ready) && !self.link_connected.get() {
            *self.live.borrow_mut() = None;
            (self.on_live)();
        }

        let Some(device) = device else {
            if self.link_connected.get() {
                self.show_link_only();
            } else {
                self.link_only.set(false);
                self.set_placeholder(&gettext("No device selected"));
            }
            return;
        };
        self.link_only.set(false);

        match device.state {
            DeviceState::Ready => {
                if !same_ready {
                    self.clear_info();
                }
                self.placeholder.set_visible(false);
                self.content.set_visible(true);
                self.battery_icon.set_icon_name(Some("battery-symbolic"));
                self.battery_label.set_label("—");
                self.notification_label.set_label("—");
                self.signal_icon
                    .set_icon_name(Some("network-cellular-signal-none-symbolic"));
                self.signal_label.set_label("—");
                self.bluetooth_icon
                    .set_icon_name(Some("bluetooth-symbolic"));
                self.bluetooth_label.set_label("—");
                self.wifi_icon
                    .set_icon_name(Some("network-wireless-symbolic"));
                self.wifi_label.set_label("—");
                self.mockup.set_form_factor(FormFactor::Phone);
                self.mockup
                    .set_description(&mockup_description(FormFactor::Phone, &device));
                self.start_load();
            }
            DeviceState::Unauthorized => {
                self.set_placeholder(&gettext("Allow USB debugging on the phone"));
            }
            DeviceState::Offline => self.set_placeholder(&gettext("Device offline")),
            DeviceState::Other(raw) => self.set_placeholder(&raw),
        }
    }

    /// Show the card from the companion link when adb has no device. The
    /// shared `LiveInfo` is fed by the phone's battery/connectivity packets.
    fn show_link_only(&self) {
        if !self.link_only.get() {
            self.link_only.set(true);
            self.placeholder.set_visible(false);
            self.content.set_visible(true);
            self.battery_icon.set_icon_name(Some("battery-symbolic"));
            self.battery_label.set_label("—");
            self.notification_label.set_label("—");
            self.signal_icon
                .set_icon_name(Some("network-cellular-signal-none-symbolic"));
            self.signal_label.set_label("—");
            self.bluetooth_icon
                .set_icon_name(Some("bluetooth-symbolic"));
            self.bluetooth_label.set_label("—");
            self.wifi_icon
                .set_icon_name(Some("network-wireless-symbolic"));
            self.wifi_label.set_label("—");
            self.mockup.set_form_factor(FormFactor::Phone);
            self.mockup.set_description(&format!(
                "{} · {}",
                gettext("Phone"),
                gettext("Companion link")
            ));
        }

        let info = self.live.borrow().clone();
        if let Some(info) = info {
            self.apply_live(&info);
        } else {
            self.apply_plugin_off();
        }
    }

    /// Poll the changing indicators every few seconds (CR-17). The full
    /// `start_load` still fetches the static details on selection.
    fn refresh_live(&self) {
        let Some(device) = self.current.borrow().clone() else {
            return;
        };
        if !device.state.is_ready() || self.loading.get() {
            return;
        }
        let Some(toolchain) = self.toolchain.clone() else {
            return;
        };

        self.loading.set(true);
        let token = self.generation.get();
        let serial = device.serial.clone();
        let card = self.clone();
        glib::spawn_future_local(async move {
            let plugins = card.plugins.borrow().clone();
            let result =
                gio::spawn_blocking(move || live_info::load(&toolchain, &serial, &plugins)).await;
            card.loading.set(false);

            if card.generation.get() != token {
                return;
            }
            let Ok(info) = result else {
                return;
            };
            let Some(current) = card.current.borrow().clone() else {
                return;
            };
            if !current.state.is_ready() {
                return;
            }
            card.apply_live(&info);
        });
    }

    fn apply_live(&self, info: &LiveInfo) {
        let battery_icon = battery_icon_name(info.battery_level, info.battery_status);
        self.battery_icon.set_icon_name(Some(battery_icon.as_str()));
        self.battery_label.set_label(&battery_line(info));

        self.notification_label.set_label(
            &info
                .notification_count
                .map(|count| count.to_string())
                .unwrap_or_else(|| "—".to_owned()),
        );

        // The left icon is the live strength indicator; there is no second
        // signal icon on the right any more.
        self.wifi_icon
            .set_icon_name(Some(wifi_bars_icon(info.wifi_on, info.wifi_rssi)));
        self.wifi_label.set_label(&wifi_text(info));

        self.signal_icon
            .set_icon_name(Some(signal_icon_name(info.signal_level)));
        self.signal_label.set_label(&cell_line(info));

        let (bluetooth_icon, bluetooth_text) = match info.bluetooth_on {
            Some(true) => ("bluetooth-active-symbolic", gettext("On")),
            Some(false) => ("bluetooth-disabled-symbolic", gettext("Off")),
            None => ("bluetooth-symbolic", "—".to_owned()),
        };
        self.bluetooth_icon.set_icon_name(Some(bluetooth_icon));
        self.bluetooth_label.set_label(&bluetooth_text);
        self.apply_plugin_off();

        *self.live.borrow_mut() = Some(info.clone());
        (self.on_live)();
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
            self.battery_label.set_label("—");
            self.notification_label.set_label("—");
            self.signal_label.set_label("—");
            self.bluetooth_label.set_label("—");
            self.wifi_label.set_label("—");
            return;
        };

        let token = self.generation.get();
        let serial = device.serial.clone();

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
            card.mockup.set_form_factor(info.form_factor);
            card.mockup
                .set_description(&mockup_description(info.form_factor, &current));
            card.apply_live(&LiveInfo::from_device_info(&info));
        });
    }

    /// Re-render after the plugin switches change.
    pub fn refresh_plugins(&self) {
        self.apply_plugin_off();
        self.refresh_live();
    }

    /// A disabled plugin shows "Off" instead of stale data; its command is
    /// not polled either, see `live_info::load`.
    fn apply_plugin_off(&self) {
        let plugins = self.plugins.borrow();
        let off = gettext("Off");
        self.refresh_link_controls();
        if !plugins.is_enabled(Plugin::Battery) {
            self.battery_label.set_label(&off);
        }
        if !plugins.is_enabled(Plugin::Connectivity) {
            self.wifi_label.set_label(&off);
            self.signal_label.set_label(&off);
            self.wifi_icon
                .set_icon_name(Some("network-wireless-signal-none-symbolic"));
            self.signal_icon
                .set_icon_name(Some("network-cellular-signal-none-symbolic"));
        }
        if !plugins.is_enabled(Plugin::Notifications) {
            self.notification_label.set_label(&off);
        }
    }

    /// Ring needs both an established link and the Find phone plugin.
    fn refresh_link_controls(&self) {
        let connected = self.link_connected.get();
        let enabled = connected && self.plugins.borrow().is_enabled(Plugin::FindPhone);
        self.ring.set_sensitive(enabled);
        let tooltip = if enabled {
            gettext("Ring")
        } else if connected {
            gettext("Ring · find phone plugin is off")
        } else {
            gettext("Ring · companion link required")
        };
        self.ring.set_tooltip_text(Some(&tooltip));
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
}

fn indicator(icon: &gtk::Image, label: &gtk::Label, tooltip: &str) -> gtk::Box {
    let row = gtk::Box::new(gtk::Orientation::Horizontal, 6);
    icon.set_pixel_size(16);
    icon.set_valign(gtk::Align::Center);
    label.set_hexpand(true);
    label.set_xalign(0.0);
    label.set_ellipsize(gtk::pango::EllipsizeMode::End);
    row.append(icon);
    row.append(label);
    row.set_tooltip_text(Some(tooltip));
    row
}

/// One full-width line; the right-hand children (signal bars, bell, count)
/// stay at the edge while the label takes the remaining space.
fn indicator_row() -> gtk::Box {
    let row = gtk::Box::new(gtk::Orientation::Horizontal, 6);
    row.set_hexpand(true);
    row
}

fn battery_line(info: &LiveInfo) -> String {
    match (info.battery_level, info.battery_status) {
        (Some(level), Some(status)) => format!("{level}%  {}", battery_state_text(status)),
        (Some(level), None) => format!("{level}%"),
        _ => "—".to_owned(),
    }
}

fn battery_state_text(status: BatteryStatus) -> String {
    match status {
        BatteryStatus::Charging => gettext("Charging"),
        BatteryStatus::Discharging => gettext("Discharging"),
        BatteryStatus::NotCharging => gettext("Not charging"),
        BatteryStatus::Full => gettext("Full"),
        BatteryStatus::Unknown => "—".to_owned(),
    }
}

fn cell_line(info: &LiveInfo) -> String {
    let mut parts: Vec<String> = Vec::new();
    if let Some(sim) = &info.sim_name {
        parts.push(sim.clone());
    }
    if let Some(network) = &info.network_type {
        parts.push(network.clone());
    }
    if parts.is_empty() {
        "—".to_owned()
    } else {
        parts.join(" · ")
    }
}

fn wifi_bars_icon(on: Option<bool>, rssi: Option<i32>) -> &'static str {
    match (on, rssi) {
        (Some(true), Some(rssi)) => wifi_signal_icon(rssi),
        (Some(true), None) => "network-wireless-symbolic",
        (Some(false), _) => "network-wireless-disabled-symbolic",
        (None, _) => "network-wireless-symbolic",
    }
}

/// Adwaita ships `battery-level-{0,10,...,100}[-charging|-plugged-in|-charged]`
/// icons; pick the matching bucket instead of a generic battery.
fn battery_icon_name(level: Option<u8>, status: Option<BatteryStatus>) -> String {
    let Some(level) = level else {
        return "battery-symbolic".to_owned();
    };

    let bucket = (level.min(100) / 10) * 10;
    let suffix = match status {
        Some(BatteryStatus::Charging) => "-charging",
        Some(BatteryStatus::NotCharging) => "-plugged-in",
        Some(BatteryStatus::Full) if bucket < 100 => "-plugged-in",
        Some(BatteryStatus::Full) => "-charged",
        _ => "",
    };

    format!("battery-level-{bucket}{suffix}-symbolic")
}

fn signal_icon_name(level: Option<u8>) -> &'static str {
    match level.unwrap_or(0) {
        0 => "network-cellular-signal-none-symbolic",
        1 | 2 => "network-cellular-signal-ok-symbolic",
        3 => "network-cellular-signal-good-symbolic",
        _ => "network-cellular-signal-excellent-symbolic",
    }
}

/// The label beside the live Wi-Fi strength icon.
fn wifi_text(info: &LiveInfo) -> String {
    match info.wifi_on {
        Some(false) => gettext("Off"),
        Some(true) => info.wifi_ssid.clone().unwrap_or_else(|| gettext("On")),
        None => "—".to_owned(),
    }
}

fn wifi_signal_icon(rssi: i32) -> &'static str {
    if rssi >= -60 {
        "network-wireless-signal-excellent-symbolic"
    } else if rssi >= -70 {
        "network-wireless-signal-good-symbolic"
    } else if rssi >= -80 {
        "network-wireless-signal-ok-symbolic"
    } else {
        "network-wireless-signal-weak-symbolic"
    }
}

fn connection_label(device: &Device) -> String {
    if device.is_usb() {
        gettext("USB")
    } else {
        gettext("Wi-Fi")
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

#[cfg(test)]
mod tests {
    use super::{battery_icon_name, signal_icon_name, wifi_signal_icon};
    use crate::core::device_info::BatteryStatus;

    #[test]
    fn picks_signal_icons_by_level() {
        assert_eq!(
            signal_icon_name(None),
            "network-cellular-signal-none-symbolic"
        );
        assert_eq!(
            signal_icon_name(Some(2)),
            "network-cellular-signal-ok-symbolic"
        );
        assert_eq!(
            signal_icon_name(Some(3)),
            "network-cellular-signal-good-symbolic"
        );
        assert_eq!(
            signal_icon_name(Some(4)),
            "network-cellular-signal-excellent-symbolic"
        );
    }

    #[test]
    fn picks_battery_icons_by_level_and_status() {
        assert_eq!(battery_icon_name(None, None), "battery-symbolic");
        assert_eq!(
            battery_icon_name(Some(75), Some(BatteryStatus::Discharging)),
            "battery-level-70-symbolic"
        );
        assert_eq!(
            battery_icon_name(Some(75), Some(BatteryStatus::Charging)),
            "battery-level-70-charging-symbolic"
        );
        assert_eq!(
            battery_icon_name(Some(100), Some(BatteryStatus::Full)),
            "battery-level-100-charged-symbolic"
        );
        assert_eq!(
            battery_icon_name(Some(66), Some(BatteryStatus::NotCharging)),
            "battery-level-60-plugged-in-symbolic"
        );
    }
    #[test]
    fn picks_wifi_icons_by_rssi() {
        assert_eq!(
            wifi_signal_icon(-50),
            "network-wireless-signal-excellent-symbolic"
        );
        assert_eq!(
            wifi_signal_icon(-65),
            "network-wireless-signal-good-symbolic"
        );
        assert_eq!(wifi_signal_icon(-75), "network-wireless-signal-ok-symbolic");
        assert_eq!(
            wifi_signal_icon(-85),
            "network-wireless-signal-weak-symbolic"
        );
    }
}
