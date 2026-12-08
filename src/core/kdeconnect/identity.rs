// SPDX-License-Identifier: GPL-3.0-or-later

//! KDE Connect identity and network packets.
//!
//! A packet is one JSON object per line: `{id, type, body}`. The desktop and
//! Android implementations agree on protocol version 8, the identity packet
//! type `kdeconnect.identity`, and the fields below (see
//! `core/deviceinfo.h` in kdeconnect-kde). Every fact used here is checked
//! against that source; nothing is guessed.

use std::time::{SystemTime, UNIX_EPOCH};

use serde::{Deserialize, Serialize};

/// Protocol version Taoot implements. The phone's KDE Connect app also
/// reports 8; the desktop refuses peers below 8.
pub const PROTOCOL_VERSION: i32 = 8;

/// The only packet type needed before pairing.
pub const PACKET_TYPE_IDENTITY: &str = "kdeconnect.identity";

/// KDE Connect's fixed discovery port; the TCP server also starts here.
pub const UDP_PORT: u16 = 1716;
pub const TCP_PORT_MIN: u16 = 1716;
pub const TCP_PORT_MAX: u16 = 1764;

/// Device IDs are 32-38 characters of `[A-Za-z0-9_-]` (deviceinfo.h).
const DEVICE_ID_MIN: usize = 32;
const DEVICE_ID_MAX: usize = 38;

/// Device names lose these characters and are cut to 32 characters
/// (`DeviceInfo::filterName`), so the phone shows the same name KDE does.
const NAME_INVALID: &[char] = &[
    '"', '\'', ',', ';', ':', '.', '!', '?', '(', ')', '[', ']', '<', '>',
];
const NAME_MAX: usize = 32;

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum DeviceType {
    Desktop,
    Laptop,
    Phone,
    Tablet,
    Tv,
    Unknown,
}

impl DeviceType {
    pub fn as_str(self) -> &'static str {
        match self {
            Self::Desktop => "desktop",
            Self::Laptop => "laptop",
            Self::Phone => "phone",
            Self::Tablet => "tablet",
            Self::Tv => "tv",
            Self::Unknown => "unknown",
        }
    }

    fn from_str(raw: &str) -> Self {
        match raw {
            "desktop" => Self::Desktop,
            "laptop" => Self::Laptop,
            "phone" | "smartphone" => Self::Phone,
            "tablet" => Self::Tablet,
            "tv" => Self::Tv,
            _ => Self::Unknown,
        }
    }
}

/// One line of the protocol: `{"id":…,"type":…,"body":…}`.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct Packet {
    pub id: i64,
    #[serde(rename = "type")]
    pub kind: String,
    pub body: serde_json::Value,
    /// Present only on a packet that announces a payload. KDE puts the byte
    /// count and the transfer info next to `body`, not inside it.
    #[serde(rename = "payloadSize", skip_serializing_if = "Option::is_none")]
    pub payload_size: Option<i64>,
    #[serde(
        rename = "payloadTransferInfo",
        skip_serializing_if = "Option::is_none"
    )]
    pub payload_transfer_info: Option<serde_json::Value>,
}

impl Packet {
    pub fn new(kind: &str, body: serde_json::Value) -> Self {
        Self {
            id: now_millis(),
            kind: kind.to_owned(),
            body,
            payload_size: None,
            payload_transfer_info: None,
        }
    }

    /// Network framing: compact JSON followed by a newline
    /// (`NetworkPacket::serialize`).
    pub fn to_bytes(&self) -> Vec<u8> {
        let mut bytes = serde_json::to_vec(self).unwrap_or_default();
        bytes.push(b'\n');
        bytes
    }

    /// Parse one packet from a datagram or a line read from the socket.
    pub fn parse(bytes: &[u8]) -> Option<Self> {
        let packet: Self = serde_json::from_slice(bytes).ok()?;
        if packet.kind.is_empty() {
            return None;
        }
        Some(packet)
    }

    pub fn body_str(&self, key: &str) -> Option<&str> {
        self.body.get(key)?.as_str()
    }

    pub fn body_i64(&self, key: &str) -> Option<i64> {
        self.body.get(key)?.as_i64()
    }

    pub fn body_u16(&self, key: &str) -> Option<u16> {
        u16::try_from(self.body.get(key)?.as_u64()?).ok()
    }
}

/// What Taoot calls itself on the network.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Identity {
    pub device_id: String,
    pub device_name: String,
    pub device_type: DeviceType,
    pub protocol_version: i32,
    pub incoming_capabilities: Vec<String>,
    pub outgoing_capabilities: Vec<String>,
}

impl Identity {
    pub fn new(device_id: String, device_name: String) -> Self {
        Self {
            device_id,
            device_name: filter_device_name(&device_name),
            device_type: DeviceType::Desktop,
            protocol_version: PROTOCOL_VERSION,
            incoming_capabilities: Vec::new(),
            outgoing_capabilities: Vec::new(),
        }
    }

    /// Announcement broadcast on UDP. Only these four fields are needed
    /// (`DeviceInfo::toUdpDiscoveryPacket`).
    pub fn discovery_packet(&self, tcp_port: u16) -> Packet {
        Packet::new(
            PACKET_TYPE_IDENTITY,
            serde_json::json!({
                "deviceId": self.device_id,
                "deviceName": self.device_name,
                "protocolVersion": self.protocol_version,
                "tcpPort": tcp_port,
            }),
        )
    }

    /// First packet on a new TCP connection, sent before TLS
    /// (`DeviceInfo::toConnectionPacket`).
    pub fn connection_packet(&self, target_id: &str, target_protocol: i32) -> Packet {
        Packet::new(
            PACKET_TYPE_IDENTITY,
            serde_json::json!({
                "deviceId": self.device_id,
                "deviceName": self.device_name,
                "protocolVersion": self.protocol_version,
                "targetDeviceId": target_id,
                "targetProtocolVersion": target_protocol,
            }),
        )
    }

    /// Full identity exchanged inside TLS (`DeviceInfo::toIdentityPacket`).
    pub fn identity_packet(&self) -> Packet {
        Packet::new(
            PACKET_TYPE_IDENTITY,
            serde_json::json!({
                "deviceId": self.device_id,
                "deviceName": self.device_name,
                "deviceType": self.device_type.as_str(),
                "protocolVersion": self.protocol_version,
                "incomingCapabilities": self.incoming_capabilities,
                "outgoingCapabilities": self.outgoing_capabilities,
            }),
        )
    }

    /// Read a full identity packet. A missing name becomes "Unknown device";
    /// an invalid device ID rejects the packet, as KDE does.
    pub fn from_packet(packet: &Packet) -> Option<Self> {
        if packet.kind != PACKET_TYPE_IDENTITY {
            return None;
        }
        let device_id = packet.body_str("deviceId")?;
        if !is_valid_device_id(device_id) {
            return None;
        }

        let device_name = filter_device_name(packet.body_str("deviceName").unwrap_or_default());
        let device_type = DeviceType::from_str(packet.body_str("deviceType").unwrap_or_default());

        Some(Self {
            device_id: device_id.to_owned(),
            device_name: if device_name.is_empty() {
                "Unknown device".to_owned()
            } else {
                device_name
            },
            device_type,
            protocol_version: packet
                .body_i64("protocolVersion")
                .and_then(|value| i32::try_from(value).ok())
                .unwrap_or(0),
            incoming_capabilities: string_list(packet, "incomingCapabilities"),
            outgoing_capabilities: string_list(packet, "outgoingCapabilities"),
        })
    }
}

/// The phone's announcement as seen on the network.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Peer {
    pub identity: Identity,
    pub address: std::net::IpAddr,
    pub tcp_port: u16,
}

pub fn is_valid_device_id(device_id: &str) -> bool {
    let length = device_id.chars().count();
    (DEVICE_ID_MIN..=DEVICE_ID_MAX).contains(&length)
        && device_id
            .chars()
            .all(|ch| ch.is_ascii_alphanumeric() || ch == '_' || ch == '-')
}

pub fn filter_device_name(name: &str) -> String {
    name.chars()
        .filter(|ch| !NAME_INVALID.contains(ch))
        .take(NAME_MAX)
        .collect::<String>()
        .trim()
        .to_owned()
}

/// A discovery datagram plus its sender, if it is a valid announcement from
/// someone else.
pub fn peer_from_discovery(bytes: &[u8], address: std::net::IpAddr, own_id: &str) -> Option<Peer> {
    let packet = Packet::parse(bytes)?;
    if packet.kind != PACKET_TYPE_IDENTITY {
        return None;
    }
    let identity = Identity::from_packet(&packet)?;
    if identity.device_id == own_id {
        return None;
    }

    let tcp_port = packet.body_u16("tcpPort")?;
    if !(TCP_PORT_MIN..=TCP_PORT_MAX).contains(&tcp_port) {
        return None;
    }
    if identity.protocol_version < PROTOCOL_VERSION {
        return None;
    }

    Some(Peer {
        identity,
        address,
        tcp_port,
    })
}

fn string_list(packet: &Packet, key: &str) -> Vec<String> {
    packet
        .body
        .get(key)
        .and_then(|value| value.as_array())
        .map(|items| {
            items
                .iter()
                .filter_map(|item| item.as_str().map(str::to_owned))
                .collect()
        })
        .unwrap_or_default()
}

fn now_millis() -> i64 {
    SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .map(|duration| duration.as_millis() as i64)
        .unwrap_or(0)
}

#[cfg(test)]
mod tests {
    use super::*;

    const PHONE_ID: &str = "0123456789abcdef0123456789abcdef";

    #[test]
    fn parses_the_identity_the_phone_sent() {
        // Captured from the phone's KDE Connect app on the local network.
        let raw = br#"{"id":123,"type":"kdeconnect.identity","body":{"deviceId":"0123456789abcdef0123456789abcdef","deviceName":"Example Phone","protocolVersion":8,"tcpPort":1716}}"#;
        let peer = peer_from_discovery(
            raw,
            "192.0.2.4".parse().unwrap(),
            "someone-else-0123456789abcdef",
        )
        .unwrap();

        assert_eq!(peer.identity.device_id, PHONE_ID);
        assert_eq!(peer.identity.device_name, "Example Phone");
        assert_eq!(peer.identity.protocol_version, 8);
        assert_eq!(peer.tcp_port, 1716);
        assert_eq!(peer.address.to_string(), "192.0.2.4");
    }

    #[test]
    fn ignores_its_own_announcement() {
        let me = Identity::new(PHONE_ID.to_owned(), "Taoot".to_owned());
        let raw = me.discovery_packet(UDP_PORT).to_bytes();
        assert!(peer_from_discovery(&raw, "127.0.0.1".parse().unwrap(), PHONE_ID).is_none());
    }

    #[test]
    fn rejects_bad_device_ids() {
        assert!(!is_valid_device_id("too-short"));
        assert!(!is_valid_device_id(&format!("{} spot", "a".repeat(32))));
        assert!(is_valid_device_id(&"a".repeat(32)));
        assert!(is_valid_device_id(PHONE_ID));
        assert!(is_valid_device_id(&"a-b_c".repeat(7)[..35]));
    }

    #[test]
    fn filters_and_cuts_device_names_like_kde() {
        assert_eq!(filter_device_name("My phone (work)"), "My phone work");
        assert_eq!(filter_device_name("  hello.  "), "hello");
        assert_eq!(filter_device_name(&"x".repeat(40)).len(), NAME_MAX);
    }

    #[test]
    fn discovery_packet_carries_the_tcp_port() {
        let me = Identity::new("a".repeat(32), "Taoot".to_owned());
        let packet = me.discovery_packet(1750);
        assert_eq!(packet.kind, PACKET_TYPE_IDENTITY);
        assert_eq!(packet.body_str("deviceId"), Some("a".repeat(32).as_str()));
        assert_eq!(packet.body_u16("tcpPort"), Some(1750));
        assert_eq!(packet.body_i64("protocolVersion"), Some(8));
        assert!(packet.body.get("targetDeviceId").is_none());
    }

    #[test]
    fn connection_packet_names_the_target() {
        let me = Identity::new("a".repeat(32), "Taoot".to_owned());
        let packet = me.connection_packet(PHONE_ID, 8);
        assert_eq!(packet.body_str("targetDeviceId"), Some(PHONE_ID));
        assert_eq!(packet.body_i64("targetProtocolVersion"), Some(8));
    }

    #[test]
    fn identity_packet_round_trips_through_a_line() {
        let mut me = Identity::new("a".repeat(32), "Taoot".to_owned());
        me.device_type = DeviceType::Desktop;
        me.outgoing_capabilities = vec!["kdeconnect.ping".to_owned()];
        let bytes = me.identity_packet().to_bytes();
        assert_eq!(bytes.last(), Some(&b'\n'));

        let parsed = Packet::parse(&bytes).unwrap();
        let back = Identity::from_packet(&parsed).unwrap();
        assert_eq!(back, me);
    }

    #[test]
    fn rejects_packets_without_a_type() {
        assert!(Packet::parse(br#"{"id":1,"body":{}}"#).is_none());
        assert!(Packet::parse(b"not json").is_none());
    }

    #[test]
    fn rejects_old_protocol_versions() {
        let raw = br#"{"id":1,"type":"kdeconnect.identity","body":{"deviceId":"0123456789abcdef0123456789abcdef","protocolVersion":7,"tcpPort":1716}}"#;
        assert!(peer_from_discovery(raw, "192.0.2.4".parse().unwrap(), "other").is_none());
    }

    #[test]
    fn rejects_ports_outside_kde_range() {
        let raw = br#"{"id":1,"type":"kdeconnect.identity","body":{"deviceId":"0123456789abcdef0123456789abcdef","protocolVersion":8,"tcpPort":9999}}"#;
        assert!(peer_from_discovery(raw, "192.0.2.4".parse().unwrap(), "other").is_none());
    }
}
