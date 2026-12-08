// SPDX-License-Identifier: GPL-3.0-or-later

//! Lightweight live telemetry for the sidebar indicators (CR-17).
//!
//! The full `device_info::load` also fetches static details. This module runs
//! only the small, changing commands so it can be polled every few seconds
//! while a ready device is selected.

use std::collections::HashMap;

use crate::core::device_info::{self, BatteryStatus, DeviceInfo};
use crate::core::plugins::{Plugin, Plugins};
use crate::core::toolchain::Toolchain;

#[derive(Clone, Debug, Default, PartialEq)]
pub struct LiveInfo {
    pub battery_level: Option<u8>,
    pub battery_status: Option<BatteryStatus>,
    pub notification_count: Option<u32>,
    pub signal_level: Option<u8>,
    pub network_type: Option<String>,
    pub wifi_on: Option<bool>,
    pub wifi_rssi: Option<i32>,
    /// SSID of the connected network, from `dumpsys wifi`.
    pub wifi_ssid: Option<String>,
    /// Carrier of the SIM carrying mobile data, from `dumpsys isub`.
    pub sim_name: Option<String>,
    /// Cellular dBm for that SIM's slot.
    pub cell_dbm: Option<i32>,
    pub bluetooth_on: Option<bool>,
}

impl LiveInfo {
    /// Seed the shared live state from a full `DeviceInfo` snapshot.
    pub fn from_device_info(info: &DeviceInfo) -> Self {
        Self {
            battery_level: info.battery_level,
            battery_status: info.battery_status,
            notification_count: info.notification_count,
            signal_level: info.signal_level,
            network_type: info.network_type.clone(),
            wifi_on: info.wifi_on,
            wifi_rssi: info.wifi_rssi,
            wifi_ssid: None,
            sim_name: None,
            cell_dbm: None,
            bluetooth_on: info.bluetooth_on,
        }
    }
}

/// Query the changing fields of one ready device. Blocking; call it from a
/// worker (`gio::spawn_blocking`).
///
/// A plugin that is off is not queried at all, so switching it off stops the
/// work rather than only hiding the value (M11 rule).
pub fn load(toolchain: &Toolchain, serial: &str, plugins: &Plugins) -> LiveInfo {
    let battery_on = plugins.is_enabled(Plugin::Battery);
    let notifications_on = plugins.is_enabled(Plugin::Notifications);
    let connectivity_on = plugins.is_enabled(Plugin::Connectivity);

    let (
        battery,
        notifications,
        telephony,
        subscriptions,
        wifi,
        wifi_on,
        bluetooth,
        network,
        signal,
    ) = std::thread::scope(|scope| {
        let battery = scope.spawn(move || {
            if battery_on {
                device_info::shell(toolchain, serial, &["dumpsys", "battery"])
            } else {
                String::new()
            }
        });
        let notifications = scope.spawn(move || {
            if !notifications_on {
                return String::new();
            }
            let list = device_info::shell(toolchain, serial, &["cmd", "notification", "list"]);
            if list.contains('|') {
                list
            } else {
                device_info::shell(toolchain, serial, &["dumpsys", "notification"])
            }
        });
        let telephony = scope.spawn(move || {
            if connectivity_on {
                device_info::shell(toolchain, serial, &["dumpsys", "telephony.registry"])
            } else {
                String::new()
            }
        });
        let subscriptions = scope.spawn(move || {
            if connectivity_on {
                device_info::shell(toolchain, serial, &["dumpsys", "isub"])
            } else {
                String::new()
            }
        });
        let wifi = scope.spawn(move || {
            if connectivity_on {
                device_info::shell(toolchain, serial, &["dumpsys", "wifi"])
            } else {
                String::new()
            }
        });
        let wifi_on = scope.spawn(move || {
            if connectivity_on {
                device_info::shell(toolchain, serial, &["settings", "get", "global", "wifi_on"])
            } else {
                String::new()
            }
        });
        let bluetooth = scope.spawn(|| {
            device_info::shell(
                toolchain,
                serial,
                &["settings", "get", "global", "bluetooth_on"],
            )
        });
        let network = scope.spawn(move || {
            if connectivity_on {
                device_info::shell(toolchain, serial, &["getprop", "gsm.network.type"])
            } else {
                String::new()
            }
        });
        let signal = scope.spawn(move || {
            if connectivity_on {
                device_info::shell(toolchain, serial, &["getprop", "gsm.signal.strength"])
            } else {
                String::new()
            }
        });

        (
            join(battery),
            join(notifications),
            join(telephony),
            join(subscriptions),
            join(wifi),
            join(wifi_on),
            join(bluetooth),
            join(network),
            join(signal),
        )
    });

    let mut props = HashMap::new();
    if !network.trim().is_empty() {
        props.insert("gsm.network.type".to_owned(), network.trim().to_owned());
    }
    if !signal.trim().is_empty() {
        props.insert("gsm.signal.strength".to_owned(), signal.trim().to_owned());
    }

    let active_sim = connectivity_on
        .then(|| device_info::parse_active_sim(&subscriptions, &telephony))
        .flatten();

    let (battery_level, battery_status) = if battery_on {
        let (level, status, _) = device_info::parse_battery(&battery);
        (level, status)
    } else {
        (None, None)
    };

    LiveInfo {
        battery_level,
        battery_status,
        notification_count: notifications_on
            .then(|| device_info::parse_notification_count(&notifications))
            .flatten(),
        signal_level: connectivity_on
            .then(|| {
                active_sim
                    .as_ref()
                    .and_then(|sim| device_info::parse_cell_level(&telephony, sim.slot))
                    .or_else(|| device_info::parse_signal_level(&props, &telephony))
            })
            .flatten(),
        network_type: connectivity_on
            .then(|| device_info::parse_network_type(&props, &telephony))
            .flatten(),
        wifi_on: connectivity_on
            .then(|| device_info::parse_switch_setting(&wifi_on))
            .flatten(),
        wifi_rssi: connectivity_on
            .then(|| device_info::parse_wifi_rssi(&wifi))
            .flatten(),
        wifi_ssid: connectivity_on
            .then(|| device_info::parse_wifi_ssid(&wifi))
            .flatten(),
        sim_name: active_sim.as_ref().map(|sim| sim.name.clone()),
        cell_dbm: active_sim
            .as_ref()
            .and_then(|sim| device_info::parse_cell_dbm(&telephony, sim.slot)),
        bluetooth_on: device_info::parse_switch_setting(&bluetooth),
    }
}

fn join(handle: std::thread::ScopedJoinHandle<'_, String>) -> String {
    handle.join().unwrap_or_default()
}
