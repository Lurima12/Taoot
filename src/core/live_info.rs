// SPDX-License-Identifier: GPL-3.0-or-later

//! Lightweight live telemetry for the sidebar indicators (CR-17).
//!
//! The full `device_info::load` also fetches static details. This module runs
//! only the small, changing commands so it can be polled every few seconds
//! while a ready device is selected.

use std::collections::HashMap;

use crate::core::device_info::{self, BatteryStatus, DeviceInfo};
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
            bluetooth_on: info.bluetooth_on,
        }
    }
}

/// Query the changing fields of one ready device. Blocking; call it from a
/// worker (`gio::spawn_blocking`).
pub fn load(toolchain: &Toolchain, serial: &str) -> LiveInfo {
    let (battery, notifications, telephony, wifi, wifi_on, bluetooth, network, signal) =
        std::thread::scope(|scope| {
            let battery =
                scope.spawn(|| device_info::shell(toolchain, serial, &["dumpsys", "battery"]));
            let notifications = scope.spawn(|| {
                let list = device_info::shell(toolchain, serial, &["cmd", "notification", "list"]);
                if list.contains('|') {
                    list
                } else {
                    device_info::shell(toolchain, serial, &["dumpsys", "notification"])
                }
            });
            let telephony = scope.spawn(|| {
                device_info::shell(toolchain, serial, &["dumpsys", "telephony.registry"])
            });
            let wifi = scope.spawn(|| device_info::shell(toolchain, serial, &["dumpsys", "wifi"]));
            let wifi_on = scope.spawn(|| {
                device_info::shell(toolchain, serial, &["settings", "get", "global", "wifi_on"])
            });
            let bluetooth = scope.spawn(|| {
                device_info::shell(
                    toolchain,
                    serial,
                    &["settings", "get", "global", "bluetooth_on"],
                )
            });
            let network = scope
                .spawn(|| device_info::shell(toolchain, serial, &["getprop", "gsm.network.type"]));
            let signal = scope.spawn(|| {
                device_info::shell(toolchain, serial, &["getprop", "gsm.signal.strength"])
            });

            (
                join(battery),
                join(notifications),
                join(telephony),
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

    let (battery_level, battery_status, _) = device_info::parse_battery(&battery);

    LiveInfo {
        battery_level,
        battery_status,
        notification_count: device_info::parse_notification_count(&notifications),
        signal_level: device_info::parse_signal_level(&props, &telephony),
        network_type: device_info::parse_network_type(&props, &telephony),
        wifi_on: device_info::parse_switch_setting(&wifi_on),
        wifi_rssi: device_info::parse_wifi_rssi(&wifi),
        bluetooth_on: device_info::parse_switch_setting(&bluetooth),
    }
}

fn join(handle: std::thread::ScopedJoinHandle<'_, String>) -> String {
    handle.join().unwrap_or_default()
}
