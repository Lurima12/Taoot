// SPDX-License-Identifier: GPL-3.0-or-later

//! Tumbu's own KDE Connect identity, persisted between runs.
//!
//! KDE Connect identifies a device by a stable ID of 32–38 characters. The
//! phone remembers the ID and the TLS certificate of a paired device, so the
//! ID must survive restarts. It is generated once and then read from
//! `link.conf`; a missing or invalid ID is replaced, which also means the
//! phone has to pair again.
//!
//! The device name is "Tumbu on <host>", so a phone that also runs GSConnect
//! (which announces the bare host name) shows Tumbu as a separate computer.
//! KDE's filter is applied so the name is valid on the wire.
//!
//! Core stays free of GTK imports.

use std::fs;
use std::path::{Path, PathBuf};

use glib::KeyFile;

use crate::core::kdeconnect::identity::{Identity, filter_device_name, is_valid_device_id};

/// Tumbu's identity on the network.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct LinkSettings {
    pub device_id: String,
    pub device_name: String,
}

impl LinkSettings {
    /// Load the saved identity, creating and saving one on first start.
    pub fn load() -> Self {
        let path = settings_path();
        if let Some(settings) = Self::load_from(&path) {
            return settings;
        }

        let settings = Self::generate();
        let _ = settings.save_to(&path);
        settings
    }

    /// A fresh identity: a random UUID (valid as a KDE Connect device ID) and
    /// the Tumbu name for this computer.
    pub fn generate() -> Self {
        Self {
            device_id: glib::uuid_string_random().to_string(),
            device_name: host_device_name(),
        }
    }

    pub fn identity(&self) -> Identity {
        Identity::new(self.device_id.clone(), self.device_name.clone())
    }

    fn load_from(path: &Path) -> Option<Self> {
        let key_file = KeyFile::new();
        key_file
            .load_from_file(path, glib::KeyFileFlags::NONE)
            .ok()?;

        let device_id = key_file.string("device", "id").ok()?.to_string();
        if !is_valid_device_id(&device_id) {
            return None;
        }

        let device_name = key_file
            .string("device", "name")
            .map(|name| filter_device_name(&name))
            .unwrap_or_default();

        Some(Self {
            device_id,
            device_name: if device_name.is_empty() {
                host_device_name()
            } else {
                device_name
            },
        })
    }

    fn save_to(&self, path: &Path) -> std::io::Result<()> {
        let key_file = KeyFile::new();
        key_file.set_string("device", "id", &self.device_id);
        key_file.set_string("device", "name", &self.device_name);

        if let Some(parent) = path.parent() {
            fs::create_dir_all(parent)?;
        }

        fs::write(path, key_file.to_data())
    }
}

fn host_device_name() -> String {
    let host = filter_device_name(&glib::host_name());
    if host.is_empty() {
        "Tumbu".to_owned()
    } else {
        filter_device_name(&format!("Tumbu on {host}"))
    }
}

fn settings_path() -> PathBuf {
    glib::user_config_dir()
        .join(crate::config::APP_ID)
        .join("link.conf")
}

#[cfg(test)]
mod tests {
    use super::*;

    fn temp_path(name: &str) -> PathBuf {
        std::env::temp_dir().join(format!("tumbu-link-{}-{name}.conf", std::process::id()))
    }

    #[test]
    fn a_missing_file_means_a_fresh_identity() {
        let path = temp_path("missing");
        let _ = fs::remove_file(&path);

        assert!(LinkSettings::load_from(&path).is_none());
    }

    #[test]
    fn round_trip_keeps_the_identity() {
        let path = temp_path("round-trip");
        let settings = LinkSettings::generate();

        settings.save_to(&path).expect("save");
        let loaded = LinkSettings::load_from(&path).expect("load");

        assert_eq!(settings, loaded);
        let _ = fs::remove_file(path);
    }

    #[test]
    fn an_invalid_id_is_rejected() {
        let path = temp_path("invalid-id");
        let key_file = KeyFile::new();
        key_file.set_string("device", "id", "too-short");
        key_file.set_string("device", "name", "Desk");
        fs::write(&path, key_file.to_data()).expect("write");

        assert!(LinkSettings::load_from(&path).is_none());
        let _ = fs::remove_file(path);
    }

    #[test]
    fn a_missing_name_falls_back_to_the_host_name() {
        let path = temp_path("no-name");
        let key_file = KeyFile::new();
        key_file.set_string("device", "id", &"a".repeat(32));
        fs::write(&path, key_file.to_data()).expect("write");

        let loaded = LinkSettings::load_from(&path).expect("load");
        assert!(!loaded.device_name.is_empty());
        let _ = fs::remove_file(path);
    }

    #[test]
    fn the_generated_id_is_valid() {
        let settings = LinkSettings::generate();
        assert!(is_valid_device_id(&settings.device_id));
        assert!(!settings.device_name.is_empty());
    }
}
