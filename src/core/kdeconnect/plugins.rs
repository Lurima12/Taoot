// SPDX-License-Identifier: GPL-3.0-or-later

//! Companion plugin packets (CR-19 stage C).
//!
//! Each KDE Connect plugin is a packet type. Tumbu advertises only the types
//! it really handles and only while the matching plugin switch is on, so
//! turning a switch off stops the phone from sending that data (M11 rule).
//!
//! Packet shapes are taken from the KDE Connect desktop plugins:
//! * `plugins/battery/batteryplugin.cpp` — `currentCharge`, `isCharging`,
//!   `thresholdEvent`;
//! * `plugins/connectivity-report/connectivity_reportplugin.cpp` —
//!   `signalStrengths` keyed by subscription, each with `networkType` and
//!   `signalStrength` 0-4;
//! * `plugins/ping/pingplugin.cpp` — an optional `message`.
//!
//! Core stays free of GTK imports.

use crate::core::kdeconnect::identity::Packet;
use crate::core::plugins::{Plugin, Plugins};

pub const PACKET_TYPE_BATTERY: &str = "kdeconnect.battery";
pub const PACKET_TYPE_CONNECTIVITY: &str = "kdeconnect.connectivity_report";
pub const PACKET_TYPE_PING: &str = "kdeconnect.ping";

/// The packet types Tumbu can accept and send for the enabled plugins. The
/// phone sends a plugin's packets only when the type is in our incoming
/// capabilities, and reads ours only from the outgoing list.
pub fn capabilities(plugins: &Plugins) -> (Vec<String>, Vec<String>) {
    let mut incoming = Vec::new();
    let mut outgoing = Vec::new();

    if plugins.is_enabled(Plugin::Battery) {
        incoming.push(PACKET_TYPE_BATTERY.to_owned());
    }
    if plugins.is_enabled(Plugin::Connectivity) {
        incoming.push(PACKET_TYPE_CONNECTIVITY.to_owned());
    }
    if plugins.is_enabled(Plugin::FindPhone) {
        incoming.push(PACKET_TYPE_PING.to_owned());
        outgoing.push(PACKET_TYPE_PING.to_owned());
    }

    (incoming, outgoing)
}

/// A `kdeconnect.battery` packet. `currentCharge` is a percentage;
/// `isCharging` says whether the phone is on power.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct Battery {
    pub level: Option<u8>,
    pub charging: Option<bool>,
}

impl Battery {
    pub fn parse(packet: &Packet) -> Option<Self> {
        if packet.kind != PACKET_TYPE_BATTERY {
            return None;
        }
        let level = packet
            .body_i64("currentCharge")
            .and_then(|value| u8::try_from(value).ok())
            .filter(|level| *level <= 100);
        let charging = packet
            .body
            .get("isCharging")
            .and_then(|value| value.as_bool());

        // A packet with neither field tells us nothing.
        (level.is_some() || charging.is_some()).then_some(Self { level, charging })
    }
}

/// The best cellular subscription in a `kdeconnect.connectivity_report`.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct Connectivity {
    pub network_type: Option<String>,
    pub signal_level: Option<u8>,
}

impl Connectivity {
    /// KDE reports one entry per SIM and shows the strongest; Tumbu does the
    /// same so the sidebar matches the phone's own status bar.
    pub fn parse(packet: &Packet) -> Option<Self> {
        if packet.kind != PACKET_TYPE_CONNECTIVITY {
            return None;
        }
        let subscriptions = packet.body.get("signalStrengths")?.as_object()?;

        let mut best: Option<(u8, Connectivity)> = None;
        for subscription in subscriptions.values() {
            let network_type = subscription
                .get("networkType")
                .and_then(|value| value.as_str())
                .filter(|value| !value.is_empty())
                .map(str::to_owned);
            let level = subscription
                .get("signalStrength")
                .and_then(|value| value.as_i64())
                .and_then(|value| u8::try_from(value).ok())
                .filter(|level| *level <= 4);

            if network_type.is_none() && level.is_none() {
                continue;
            }

            let candidate = Connectivity {
                network_type,
                signal_level: level,
            };
            let stronger = best
                .as_ref()
                .is_none_or(|(best_level, _)| level.unwrap_or(0) > *best_level);
            if stronger {
                best = Some((level.unwrap_or(0), candidate));
            }
        }

        best.map(|(_, connectivity)| connectivity)
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use serde_json::json;

    fn packet(kind: &str, body: serde_json::Value) -> Packet {
        Packet::new(kind, body)
    }

    #[test]
    fn battery_reads_charge_and_charging() {
        let battery = Battery::parse(&packet(
            PACKET_TYPE_BATTERY,
            json!({"currentCharge": 55, "isCharging": true, "thresholdEvent": 0}),
        ))
        .expect("battery");

        assert_eq!(battery.level, Some(55));
        assert_eq!(battery.charging, Some(true));
    }

    #[test]
    fn battery_rejects_other_packets_and_nonsense() {
        assert!(Battery::parse(&packet(PACKET_TYPE_PING, json!({}))).is_none());
        assert_eq!(
            Battery::parse(&packet(
                PACKET_TYPE_BATTERY,
                json!({"currentCharge": 120, "isCharging": false})
            ))
            .expect("battery")
            .level,
            None
        );
        assert!(
            Battery::parse(&packet(
                PACKET_TYPE_BATTERY,
                json!({"currentCharge": 40, "isCharging": false})
            ))
            .is_some()
        );
    }

    #[test]
    fn connectivity_picks_the_strongest_sim() {
        let connectivity = Connectivity::parse(&packet(
            PACKET_TYPE_CONNECTIVITY,
            json!({
                "signalStrengths": {
                    "0": {"networkType": "LTE", "signalStrength": 2},
                    "1": {"networkType": "5G", "signalStrength": 4}
                }
            }),
        ))
        .expect("connectivity");

        assert_eq!(connectivity.network_type.as_deref(), Some("5G"));
        assert_eq!(connectivity.signal_level, Some(4));
    }

    #[test]
    fn connectivity_handles_an_unknown_sim() {
        assert!(
            Connectivity::parse(&packet(
                PACKET_TYPE_CONNECTIVITY,
                json!({"signalStrengths": {}})
            ))
            .is_none()
        );
        assert!(
            Connectivity::parse(&packet(
                PACKET_TYPE_CONNECTIVITY,
                json!({"signalStrengths": {"0": {"signalStrength": 2}}})
            ))
            .is_some()
        );
    }

    #[test]
    fn capabilities_follow_the_plugin_switches() {
        let mut plugins = Plugins::default();
        let (incoming, outgoing) = capabilities(&plugins);
        assert!(incoming.contains(&PACKET_TYPE_BATTERY.to_owned()));
        assert!(incoming.contains(&PACKET_TYPE_CONNECTIVITY.to_owned()));
        assert!(outgoing.contains(&PACKET_TYPE_PING.to_owned()));

        plugins.set_enabled(Plugin::Battery, false);
        plugins.set_enabled(Plugin::Connectivity, false);
        plugins.set_enabled(Plugin::FindPhone, false);
        let (incoming, outgoing) = capabilities(&plugins);
        assert!(incoming.is_empty());
        assert!(outgoing.is_empty());
    }
}
