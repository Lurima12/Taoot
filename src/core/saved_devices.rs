// SPDX-License-Identifier: GPL-3.0-or-later

//! Saved wireless devices (name + address, never a pairing code).
//!
//! Stored in a GKeyFile under the app config dir, one group per device name,
//! with a single `address` key.

use std::path::PathBuf;

use glib::KeyFile;

use crate::config;

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct SavedDevice {
    pub name: String,
    pub address: String,
}

pub fn list() -> Vec<SavedDevice> {
    let keyfile = KeyFile::new();
    if keyfile
        .load_from_file(path(), glib::KeyFileFlags::NONE)
        .is_err()
    {
        return Vec::new();
    }

    keyfile
        .groups()
        .iter()
        .filter_map(|group| {
            let address = keyfile.string(group, "address").ok()?.to_string();
            Some(SavedDevice {
                name: group.to_string(),
                address,
            })
        })
        .collect()
}

pub fn save(device: &SavedDevice) -> Result<(), String> {
    let name = device.name.trim();
    if !valid_name(name) {
        return Err("Device names cannot be empty or contain [ ] or a newline".to_owned());
    }
    let address = device.address.trim();
    if address.is_empty() {
        return Err("The address is empty".to_owned());
    }

    let path = path();
    if let Some(parent) = path.parent() {
        std::fs::create_dir_all(parent).map_err(|err| format!("{}: {err}", parent.display()))?;
    }

    let keyfile = KeyFile::new();
    let _ = keyfile.load_from_file(&path, glib::KeyFileFlags::NONE);
    if keyfile.has_group(name) {
        let _ = keyfile.remove_group(name);
    }
    keyfile.set_string(name, "address", address);

    keyfile
        .save_to_file(&path)
        .map_err(|err| format!("{}: {err}", path.display()))
}

pub fn remove(name: &str) -> Result<(), String> {
    let path = path();
    let keyfile = KeyFile::new();
    if keyfile
        .load_from_file(&path, glib::KeyFileFlags::NONE)
        .is_err()
    {
        return Ok(());
    }

    if !keyfile.has_group(name) {
        return Ok(());
    }
    let _ = keyfile.remove_group(name);

    keyfile
        .save_to_file(&path)
        .map_err(|err| format!("{}: {err}", path.display()))
}

fn path() -> PathBuf {
    glib::user_config_dir()
        .join(config::APP_ID)
        .join("saved-devices.ini")
}

fn valid_name(name: &str) -> bool {
    !name.is_empty() && !name.chars().any(|c| matches!(c, '[' | ']' | '\n' | '\r'))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn keyfile_round_trip_keeps_name_and_address() {
        let keyfile = KeyFile::new();
        keyfile.set_string("Example Phone", "address", "192.0.2.42:5555");

        let device = SavedDevice {
            name: "Example Phone".to_owned(),
            address: keyfile
                .string("Example Phone", "address")
                .unwrap()
                .to_string(),
        };
        assert_eq!(device.address, "192.0.2.42:5555");
        assert_eq!(keyfile.groups().len(), 1);
    }

    #[test]
    fn rejects_unsafe_names_and_empty_addresses() {
        assert!(valid_name("Example Phone"));
        assert!(valid_name("Phone Wi-Fi"));
        assert!(!valid_name(""));
        assert!(!valid_name("a[b"));

        let empty = SavedDevice {
            name: "X".to_owned(),
            address: "  ".to_owned(),
        };
        assert!(save(&empty).is_err());
    }
}
