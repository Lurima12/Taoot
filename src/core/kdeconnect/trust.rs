// SPDX-License-Identifier: GPL-3.0-or-later

//! Paired KDE Connect devices.
//!
//! Pairing pins the phone's TLS certificate. The device ID and certificate are
//! kept in `trusted.conf` so a restart stays paired; the certificate is stored
//! as PEM and its fingerprint is derived when needed. Unpairing removes the
//! entry, which is also what makes Taoot reject that certificate later.
//!
//! Core stays free of GTK imports.

use std::fs;
use std::path::{Path, PathBuf};

use glib::KeyFile;
use openssl::x509::X509;

use crate::core::kdeconnect::cert::certificate_from_pem;

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct TrustedDevice {
    pub id: String,
    pub name: String,
    pub certificate: String,
    pub protocol_version: i32,
}

impl TrustedDevice {
    pub fn certificate(&self) -> Option<X509> {
        certificate_from_pem(&self.certificate)
    }
}

#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct TrustedDevices {
    devices: Vec<TrustedDevice>,
}

impl TrustedDevices {
    pub fn load() -> Self {
        Self::load_from(&settings_path()).unwrap_or_default()
    }

    pub fn save(&self) {
        let _ = self.save_to(&settings_path());
    }

    pub fn get(&self, id: &str) -> Option<&TrustedDevice> {
        self.devices.iter().find(|device| device.id == id)
    }

    pub fn certificate(&self, id: &str) -> Option<X509> {
        self.get(id).and_then(TrustedDevice::certificate)
    }

    pub fn insert(&mut self, device: TrustedDevice) {
        match self.devices.iter_mut().find(|known| known.id == device.id) {
            Some(known) => *known = device,
            None => self.devices.push(device),
        }
    }

    pub fn remove(&mut self, id: &str) -> bool {
        let before = self.devices.len();
        self.devices.retain(|device| device.id != id);
        self.devices.len() != before
    }

    pub fn all(&self) -> &[TrustedDevice] {
        &self.devices
    }

    fn load_from(path: &Path) -> Option<Self> {
        let key_file = KeyFile::new();
        key_file
            .load_from_file(path, glib::KeyFileFlags::NONE)
            .ok()?;

        let mut devices = Vec::new();
        for group in key_file.groups() {
            let id = group.as_str();
            let Ok(certificate) = key_file.string(id, "certificate") else {
                continue;
            };
            if certificate_from_pem(&certificate).is_none() {
                continue;
            }

            devices.push(TrustedDevice {
                id: id.to_owned(),
                name: key_file
                    .string(id, "name")
                    .map(|name| name.to_string())
                    .unwrap_or_default(),
                certificate: certificate.to_string(),
                protocol_version: key_file.integer(id, "protocol_version").unwrap_or(0),
            });
        }

        Some(Self { devices })
    }

    fn save_to(&self, path: &Path) -> std::io::Result<()> {
        let key_file = KeyFile::new();
        for device in &self.devices {
            key_file.set_string(&device.id, "name", &device.name);
            key_file.set_string(&device.id, "certificate", &device.certificate);
            key_file.set_integer(&device.id, "protocol_version", device.protocol_version);
        }

        if let Some(parent) = path.parent() {
            fs::create_dir_all(parent)?;
        }

        fs::write(path, key_file.to_data())
    }
}

fn settings_path() -> PathBuf {
    glib::user_config_dir()
        .join(crate::config::APP_ID)
        .join("trusted.conf")
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::core::kdeconnect::cert::Certificate;

    fn temp_path(name: &str) -> PathBuf {
        std::env::temp_dir().join(format!("taoot-trust-{}-{name}.conf", std::process::id()))
    }

    fn device(id: &str, name: &str) -> TrustedDevice {
        let certificate = Certificate::generate(id).expect("certificate");
        TrustedDevice {
            id: id.to_owned(),
            name: name.to_owned(),
            certificate: certificate.pem().expect("pem"),
            protocol_version: 8,
        }
    }

    #[test]
    fn round_trip_keeps_the_certificate() {
        let path = temp_path("round-trip");
        let mut devices = TrustedDevices::default();
        let phone = device(&"a".repeat(32), "Phone");
        devices.insert(phone.clone());

        devices.save_to(&path).expect("save");
        let loaded = TrustedDevices::load_from(&path).expect("load");

        assert_eq!(loaded.all(), &[phone]);
        assert!(loaded.certificate(&"a".repeat(32)).is_some());
        let _ = fs::remove_file(path);
    }

    #[test]
    fn a_device_can_be_replaced_and_removed() {
        let mut devices = TrustedDevices::default();
        let id = "b".repeat(32);

        devices.insert(device(&id, "Old name"));
        devices.insert(device(&id, "New name"));

        assert_eq!(devices.all().len(), 1);
        assert_eq!(devices.get(&id).map(|d| d.name.as_str()), Some("New name"));
        assert!(devices.remove(&id));
        assert!(devices.get(&id).is_none());
    }

    #[test]
    fn a_corrupt_entry_is_skipped() {
        let path = temp_path("corrupt");
        let key_file = KeyFile::new();
        key_file.set_string("broken", "name", "Broken");
        key_file.set_string("broken", "certificate", "not a certificate");
        fs::write(&path, key_file.to_data()).expect("write");

        let loaded = TrustedDevices::load_from(&path).expect("load");
        assert!(loaded.all().is_empty());
        let _ = fs::remove_file(path);
    }

    #[test]
    fn a_missing_file_means_no_devices() {
        let path = temp_path("missing");
        let _ = fs::remove_file(&path);
        assert!(TrustedDevices::load_from(&path).is_none());
    }
}
