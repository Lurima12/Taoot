// SPDX-License-Identifier: GPL-3.0-or-later

//! Multimedia control (MPRIS), the desktop half of KDE Connect's plugin.
//!
//! The phone is the controller: Tumbu lists the MPRIS players on this
//! session, sends their state and performs the requested actions. Facts from
//! `plugins/mpriscontrol/mpriscontrolplugin.cpp`:
//!
//! * `kdeconnect.mpris` with `playerList` and `supportAlbumArtPayload`;
//! * per player: `player`, `title`/`artist`/`album`/`albumArtUrl`,
//!   `length`/`pos` in milliseconds, `isPlaying` and the `can*` flags,
//!   `volume` as 0-100;
//! * `kdeconnect.mpris.request` with `player`, `action` (an MPRIS method name),
//!   `setVolume` (0-100), `Seek`, `SetPosition` (ms), `setLoopStatus`,
//!   `setShuffle`, `requestNowPlaying` and `requestPlayerList`.
//!
//! Album art is not transferred: the list says so, and the phone falls back to
//! its placeholder. Core stays free of GTK.

use std::collections::HashMap;

use gio::prelude::*;
use glib::variant::StaticVariantType;
use serde_json::json;

use crate::core::kdeconnect::identity::Packet;
use crate::core::kdeconnect::plugins::{PACKET_TYPE_MPRIS, PACKET_TYPE_MPRIS_REQUEST};

const BUS: &str = "org.freedesktop.DBus";
const ROOT_PATH: &str = "/org/mpris/MediaPlayer2";
const ROOT_INTERFACE: &str = "org.mpris.MediaPlayer2";
const PLAYER_INTERFACE: &str = "org.mpris.MediaPlayer2.Player";
const PROPERTIES: &str = "org.freedesktop.DBus.Properties";

pub struct Player {
    /// The name shown to the phone (MPRIS Identity, made unique).
    pub key: String,
    pub service: String,
}

pub fn players() -> Vec<Player> {
    let Ok(connection) = gio::bus_get_sync(gio::BusType::Session, None::<&gio::Cancellable>) else {
        return Vec::new();
    };
    let names = match connection.call_sync(
        Some(BUS),
        "/org/freedesktop/DBus",
        BUS,
        "ListNames",
        None,
        Some(&<(Vec<String>,)>::static_variant_type()),
        gio::DBusCallFlags::NONE,
        2_000,
        None::<&gio::Cancellable>,
    ) {
        Ok(reply) => reply
            .get::<(Vec<String>,)>()
            .map(|(names,)| names)
            .unwrap_or_default(),
        Err(_) => return Vec::new(),
    };

    let mut players: Vec<Player> = Vec::new();
    for service in names {
        if !service.starts_with("org.mpris.MediaPlayer2.")
            || service == "org.mpris.MediaPlayer2.playerctld"
            || service.starts_with("org.mpris.MediaPlayer2.kdeconnect.")
        {
            continue;
        }
        let identity = identity(&connection, &service)
            .unwrap_or_else(|| service["org.mpris.MediaPlayer2.".len()..].to_owned());
        let mut key = identity.clone();
        let mut index = 2;
        while players.iter().any(|player| player.key == key) {
            key = format!("{identity} [{index}]");
            index += 1;
        }
        players.push(Player { key, service });
    }
    players.sort_by(|a, b| a.key.cmp(&b.key));
    players
}

pub fn player_list_packet() -> Packet {
    let list: Vec<String> = players().into_iter().map(|player| player.key).collect();
    Packet::new(
        PACKET_TYPE_MPRIS,
        json!({
            "playerList": list,
            "supportAlbumArtPayload": false,
        }),
    )
}

/// Apply one `kdeconnect.mpris.request` and return the reply packets (usually
/// one state packet).
pub fn handle_request(packet: &Packet) -> Vec<Packet> {
    if packet.kind != PACKET_TYPE_MPRIS_REQUEST {
        return Vec::new();
    }
    let requested = packet.body_str("player").unwrap_or_default();
    eprintln!(
        "mpris: request player={requested:?} action={:?}",
        packet.body_str("action")
    );
    let players = players();
    let Some(player) = players.iter().find(|player| player.key == requested) else {
        return vec![player_list_packet()];
    };

    let Ok(connection) = gio::bus_get_sync(gio::BusType::Session, None::<&gio::Cancellable>) else {
        return Vec::new();
    };

    if let Some(action) = packet.body_str("action") {
        let allowed = ["PlayPause", "Play", "Pause", "Next", "Previous", "Stop"];
        if allowed.contains(&action) {
            call_method(&connection, &player.service, action, None);
        }
    }

    if let Some(volume) = packet
        .body
        .get("setVolume")
        .and_then(serde_json::Value::as_i64)
    {
        let value = (volume.clamp(0, 100) as f64) / 100.0;
        set_property(&connection, &player.service, "Volume", value.to_variant());
    }
    if let Some(loop_status) = packet.body_str("setLoopStatus") {
        set_property(
            &connection,
            &player.service,
            "LoopStatus",
            loop_status.to_variant(),
        );
    }
    if let Some(shuffle) = packet
        .body
        .get("setShuffle")
        .and_then(serde_json::Value::as_bool)
    {
        set_property(
            &connection,
            &player.service,
            "Shuffle",
            shuffle.to_variant(),
        );
    }
    if let Some(offset) = packet.body.get("Seek").and_then(serde_json::Value::as_i64) {
        call_method(
            &connection,
            &player.service,
            "Seek",
            Some((offset,).to_variant()),
        );
    }
    if let Some(target) = packet
        .body
        .get("SetPosition")
        .and_then(serde_json::Value::as_i64)
        && let Some(current) = current_position(&connection, &player.service)
    {
        let seek = target.saturating_mul(1_000) - current;
        call_method(
            &connection,
            &player.service,
            "Seek",
            Some((seek,).to_variant()),
        );
    }

    vec![state_packet(&connection, player)]
}

fn state_packet(connection: &gio::DBusConnection, player: &Player) -> Packet {
    let properties = all_properties(connection, &player.service).unwrap_or_default();
    let playback = properties
        .get("PlaybackStatus")
        .and_then(|value| value.get::<String>())
        .unwrap_or_default();
    let metadata = properties
        .get("Metadata")
        .and_then(metadata_map)
        .unwrap_or_default();

    let artist = metadata
        .get("xesam:artist")
        .and_then(|value| value.get::<Vec<String>>())
        .map(|artists| artists.join(", "))
        .unwrap_or_default();
    let mut title = metadata
        .get("xesam:title")
        .and_then(|value| value.get::<String>())
        .unwrap_or_default();
    let album = metadata
        .get("xesam:album")
        .and_then(|value| value.get::<String>())
        .unwrap_or_default();
    let album_art = metadata
        .get("mpris:artUrl")
        .and_then(|value| value.get::<String>())
        .unwrap_or_default();
    if title.is_empty()
        && artist.is_empty()
        && let Some(url) = metadata
            .get("xesam:url")
            .and_then(|value| value.get::<String>())
    {
        title = url.rsplit('/').next().unwrap_or(&url).to_owned();
    }
    let length = metadata
        .get("mpris:length")
        .and_then(|value| value.get::<i64>())
        .map(|micros| micros / 1_000)
        .unwrap_or(0);

    let position = properties
        .get("Position")
        .and_then(|value| value.get::<i64>())
        .map(|micros| micros / 1_000)
        .unwrap_or(0);
    let volume = properties
        .get("Volume")
        .and_then(|value| value.get::<f64>())
        .map(|value| (value * 100.0).round() as i64)
        .unwrap_or(0);
    let boolean = |name: &str| {
        properties
            .get(name)
            .and_then(|value| value.get::<bool>())
            .unwrap_or(false)
    };

    Packet::new(
        PACKET_TYPE_MPRIS,
        json!({
            "player": player.key,
            "title": title,
            "artist": artist,
            "album": album,
            "albumArtUrl": album_art,
            "length": length,
            "pos": position,
            "isPlaying": playback == "Playing",
            "volume": volume,
            "canPause": boolean("CanPause"),
            "canPlay": boolean("CanPlay"),
            "canGoNext": boolean("CanGoNext"),
            "canGoPrevious": boolean("CanGoPrevious"),
            "canSeek": boolean("CanSeek"),
            "loopStatus": properties
                .get("LoopStatus")
                .and_then(|value| value.get::<String>())
                .unwrap_or_default(),
            "shuffle": boolean("Shuffle"),
        }),
    )
}

fn identity(connection: &gio::DBusConnection, service: &str) -> Option<String> {
    let reply = connection
        .call_sync(
            Some(service),
            ROOT_PATH,
            PROPERTIES,
            "Get",
            Some(&(ROOT_INTERFACE, "Identity").to_variant()),
            Some(&<(glib::Variant,)>::static_variant_type()),
            gio::DBusCallFlags::NONE,
            2_000,
            None::<&gio::Cancellable>,
        )
        .ok()?;
    let (value,) = reply.get::<(glib::Variant,)>()?;
    value.get::<String>().filter(|name| !name.is_empty())
}

fn all_properties(
    connection: &gio::DBusConnection,
    service: &str,
) -> Option<HashMap<String, glib::Variant>> {
    let reply = connection
        .call_sync(
            Some(service),
            ROOT_PATH,
            PROPERTIES,
            "GetAll",
            Some(&(PLAYER_INTERFACE,).to_variant()),
            Some(&<(HashMap<String, glib::Variant>,)>::static_variant_type()),
            gio::DBusCallFlags::NONE,
            2_000,
            None::<&gio::Cancellable>,
        )
        .ok()?;
    reply
        .get::<(HashMap<String, glib::Variant>,)>()
        .map(|(properties,)| properties)
}

fn metadata_map(value: &glib::Variant) -> Option<HashMap<String, glib::Variant>> {
    value.get::<HashMap<String, glib::Variant>>()
}

fn current_position(connection: &gio::DBusConnection, service: &str) -> Option<i64> {
    all_properties(connection, service)?
        .get("Position")
        .and_then(|value| value.get::<i64>())
}

fn call_method(
    connection: &gio::DBusConnection,
    service: &str,
    method: &str,
    parameters: Option<glib::Variant>,
) {
    let _ = connection.call_sync(
        Some(service),
        ROOT_PATH,
        PLAYER_INTERFACE,
        method,
        parameters.as_ref(),
        None,
        gio::DBusCallFlags::NONE,
        2_000,
        None::<&gio::Cancellable>,
    );
}

fn set_property(
    connection: &gio::DBusConnection,
    service: &str,
    property: &str,
    value: glib::Variant,
) {
    let _ = connection.call_sync(
        Some(service),
        ROOT_PATH,
        PROPERTIES,
        "Set",
        Some(&(PLAYER_INTERFACE, property, value).to_variant()),
        None,
        gio::DBusCallFlags::NONE,
        2_000,
        None::<&gio::Cancellable>,
    );
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn list_packet_has_the_fields_the_phone_reads() {
        let packet = player_list_packet();
        assert_eq!(packet.kind, PACKET_TYPE_MPRIS);
        assert!(packet.body.get("playerList").is_some());
        assert_eq!(packet.body["supportAlbumArtPayload"], false);
    }

    #[test]
    fn unrelated_packets_are_ignored() {
        let packet = Packet::new(
            crate::core::kdeconnect::plugins::PACKET_TYPE_MOUSEPAD_REQUEST,
            json!({}),
        );
        assert!(handle_request(&packet).is_empty());
    }
}
