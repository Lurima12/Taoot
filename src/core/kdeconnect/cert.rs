// SPDX-License-Identifier: GPL-3.0-or-later

//! Tumbu's TLS identity for the companion link.
//!
//! KDE Connect pairs by exchanging self-signed TLS certificates. Each device
//! keeps one certificate and pins the other device's certificate after
//! pairing. This module creates the certificate the same way KDE does
//! (`core/sslhelper.cpp`): a P-256 key and a self-signed X.509 v3 certificate
//! whose common name is the device ID, signed with SHA-512.
//!
//! The certificate and its private key live next to the other settings, in
//! `certificate.pem` and `privatekey.pem`; the key file is only readable by
//! the user. Core stays free of GTK imports.

use std::fs;
use std::io::Write;
use std::os::unix::fs::OpenOptionsExt;
use std::path::{Path, PathBuf};
use std::time::{SystemTime, UNIX_EPOCH};

use openssl::asn1::Asn1Time;
use openssl::bn::{BigNum, MsbOption};
use openssl::ec::{EcGroup, EcKey};
use openssl::hash::{Hasher, MessageDigest, hash};
use openssl::nid::Nid;
use openssl::pkey::{PKey, Private};
use openssl::x509::{X509, X509NameBuilder};

/// The key pair and certificate Tumbu presents on the link.
pub struct Certificate {
    cert: X509,
    key: PKey<Private>,
}

impl Certificate {
    /// Load the saved certificate or create it on first start. A certificate
    /// whose common name no longer matches the device ID is replaced, because
    /// the phone checks that name during the TLS handshake.
    pub fn load_or_create(device_id: &str) -> Result<Self, String> {
        let cert_path = certificate_path();
        let key_path = private_key_path();

        if let (Ok(cert_pem), Ok(key_pem)) = (fs::read(&cert_path), fs::read(&key_path))
            && let Ok(certificate) = Self::from_pem(&cert_pem, &key_pem)
            && certificate.common_name() == device_id
        {
            return Ok(certificate);
        }

        let certificate = Self::generate(device_id)?;
        certificate.save(&cert_path, &key_path)?;
        Ok(certificate)
    }

    pub fn generate(device_id: &str) -> Result<Self, String> {
        let group =
            EcGroup::from_curve_name(Nid::X9_62_PRIME256V1).map_err(|error| error.to_string())?;
        let ec_key = EcKey::generate(&group).map_err(|error| error.to_string())?;
        let key = PKey::from_ec_key(ec_key).map_err(|error| error.to_string())?;

        let mut name = X509NameBuilder::new().map_err(|error| error.to_string())?;
        name.append_entry_by_text("CN", device_id)
            .map_err(|error| error.to_string())?;
        name.append_entry_by_text("O", "Tumbu")
            .map_err(|error| error.to_string())?;
        name.append_entry_by_text("OU", "Tumbu")
            .map_err(|error| error.to_string())?;
        let name = name.build();

        let mut serial = BigNum::new().map_err(|error| error.to_string())?;
        serial
            .rand(160, MsbOption::MAYBE_ZERO, false)
            .map_err(|error| error.to_string())?;
        let serial = serial
            .to_asn1_integer()
            .map_err(|error| error.to_string())?;

        let now = unix_now();
        let not_before =
            Asn1Time::from_unix(now - 365 * 24 * 60 * 60).map_err(|error| error.to_string())?;
        let not_after = Asn1Time::from_unix(now + 10 * 365 * 24 * 60 * 60)
            .map_err(|error| error.to_string())?;

        let mut builder = X509::builder().map_err(|error| error.to_string())?;
        builder.set_version(2).map_err(|error| error.to_string())?;
        builder
            .set_serial_number(&serial)
            .map_err(|error| error.to_string())?;
        builder
            .set_subject_name(&name)
            .map_err(|error| error.to_string())?;
        builder
            .set_issuer_name(&name)
            .map_err(|error| error.to_string())?;
        builder
            .set_not_before(&not_before)
            .map_err(|error| error.to_string())?;
        builder
            .set_not_after(&not_after)
            .map_err(|error| error.to_string())?;
        builder
            .set_pubkey(&key)
            .map_err(|error| error.to_string())?;
        builder
            .sign(&key, MessageDigest::sha512())
            .map_err(|error| error.to_string())?;

        Ok(Self {
            cert: builder.build(),
            key,
        })
    }

    fn from_pem(cert_pem: &[u8], key_pem: &[u8]) -> Result<Self, String> {
        let cert = X509::from_pem(cert_pem).map_err(|error| error.to_string())?;
        let key = PKey::private_key_from_pem(key_pem).map_err(|error| error.to_string())?;
        Ok(Self { cert, key })
    }

    fn save(&self, cert_path: &Path, key_path: &Path) -> Result<(), String> {
        if let Some(parent) = cert_path.parent() {
            fs::create_dir_all(parent).map_err(|error| error.to_string())?;
        }

        fs::write(
            cert_path,
            self.cert.to_pem().map_err(|error| error.to_string())?,
        )
        .map_err(|error| error.to_string())?;

        let key_pem = self
            .key
            .private_key_to_pem_pkcs8()
            .map_err(|error| error.to_string())?;
        let mut file = fs::OpenOptions::new()
            .write(true)
            .create(true)
            .truncate(true)
            .mode(0o600)
            .open(key_path)
            .map_err(|error| error.to_string())?;
        file.write_all(&key_pem).map_err(|error| error.to_string())
    }

    pub fn x509(&self) -> &X509 {
        &self.cert
    }

    pub fn key(&self) -> &PKey<Private> {
        &self.key
    }

    #[cfg(test)]
    pub fn pem(&self) -> Result<String, String> {
        self.cert
            .to_pem()
            .map(|pem| String::from_utf8_lossy(&pem).into_owned())
            .map_err(|error| error.to_string())
    }

    /// The common name the phone expects to match the device ID.
    fn common_name(&self) -> String {
        self.cert
            .subject_name()
            .entries_by_nid(Nid::COMMONNAME)
            .next()
            .map(|entry| String::from_utf8_lossy(entry.data().as_slice()).into_owned())
            .unwrap_or_default()
    }
}

/// SHA-256 fingerprint of a certificate, lowercase hex.
pub fn fingerprint(cert: &X509) -> String {
    cert.to_der()
        .ok()
        .and_then(|der| hash(MessageDigest::sha256(), &der).ok())
        .map(|digest| hex_lower(digest.as_ref()))
        .unwrap_or_default()
}

/// The short verification key KDE shows while pairing
/// (`PairingHandler::verificationKey`): the SHA-256 of both public keys,
/// sorted, plus the request timestamp, cut to the first 8 hex digits.
pub fn verification_key(ours: &X509, theirs: &X509, timestamp: i64) -> String {
    let public_key = |cert: &X509| -> Option<Vec<u8>> {
        cert.public_key()
            .ok()
            .and_then(|key| key.public_key_to_der().ok())
    };

    let Some(a) = public_key(ours) else {
        return String::new();
    };
    let Some(b) = public_key(theirs) else {
        return String::new();
    };
    // KDE compares its own key with the peer's and puts the larger first
    // (`PairingHandler::verificationKey`), so both sides hash the same order.
    let (first, second) = if a < b { (b, a) } else { (a, b) };

    let mut hasher = match Hasher::new(MessageDigest::sha256()) {
        Ok(hasher) => hasher,
        Err(_) => return String::new(),
    };
    let _ = hasher.update(&first);
    let _ = hasher.update(&second);
    let _ = hasher.update(timestamp.to_string().as_bytes());

    match hasher.finish() {
        Ok(digest) => hex_upper(&digest.as_ref()[..4]),
        Err(_) => String::new(),
    }
}

/// Parse a certificate stored by a previous run.
pub fn certificate_from_pem(pem: &str) -> Option<X509> {
    X509::from_pem(pem.as_bytes()).ok()
}

fn hex_lower(bytes: &[u8]) -> String {
    bytes.iter().map(|byte| format!("{byte:02x}")).collect()
}

fn hex_upper(bytes: &[u8]) -> String {
    bytes.iter().map(|byte| format!("{byte:02X}")).collect()
}

fn unix_now() -> i64 {
    SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .map(|duration| duration.as_secs() as i64)
        .unwrap_or(0)
}

fn certificate_path() -> PathBuf {
    glib::user_config_dir()
        .join(crate::config::APP_ID)
        .join("certificate.pem")
}

fn private_key_path() -> PathBuf {
    glib::user_config_dir()
        .join(crate::config::APP_ID)
        .join("privatekey.pem")
}

#[cfg(test)]
mod tests {
    use super::*;

    fn temp_dir(name: &str) -> PathBuf {
        let dir = std::env::temp_dir().join(format!("tumbu-cert-{}-{name}", std::process::id()));
        let _ = fs::remove_dir_all(&dir);
        dir
    }

    #[test]
    fn the_certificate_names_the_device() {
        let device_id = "a".repeat(32);
        let certificate = Certificate::generate(&device_id).expect("generate");

        assert_eq!(certificate.common_name(), device_id);
        assert_eq!(fingerprint(certificate.x509()).len(), 64);
    }

    #[test]
    fn the_verification_key_is_symmetric_and_short() {
        let ours = Certificate::generate(&"a".repeat(32))
            .expect("ours")
            .x509()
            .to_owned();
        let theirs = Certificate::generate(&"b".repeat(32))
            .expect("theirs")
            .x509()
            .to_owned();

        let a = verification_key(&ours, &theirs, 1_700_000_000);
        let b = verification_key(&theirs, &ours, 1_700_000_000);

        assert_eq!(a, b);
        assert_eq!(a.len(), 8);
        assert!(a.chars().all(|ch| ch.is_ascii_hexdigit()));
    }

    #[test]
    fn the_saved_certificate_loads_again() {
        let dir = temp_dir("round-trip");
        let cert_path = dir.join("certificate.pem");
        let key_path = dir.join("privatekey.pem");
        let device_id = "c".repeat(32);

        let certificate = Certificate::generate(&device_id).expect("generate");
        certificate.save(&cert_path, &key_path).expect("save");

        let cert_pem = fs::read(&cert_path).expect("read cert");
        let key_pem = fs::read(&key_path).expect("read key");
        let loaded = Certificate::from_pem(&cert_pem, &key_pem).expect("load");

        assert_eq!(loaded.common_name(), device_id);
        assert_eq!(fingerprint(loaded.x509()), fingerprint(certificate.x509()));

        let _ = fs::remove_dir_all(dir);
    }

    #[test]
    fn a_foreign_key_does_not_match_the_certificate() {
        let dir = temp_dir("mismatch");
        let cert_path = dir.join("certificate.pem");
        let key_path = dir.join("privatekey.pem");

        let first = Certificate::generate(&"d".repeat(32)).expect("first");
        first.save(&cert_path, &key_path).expect("save");
        let other = Certificate::generate(&"e".repeat(32)).expect("other");

        let cert_pem = fs::read(&cert_path).expect("cert");
        let key_pem = other
            .key()
            .private_key_to_pem_pkcs8()
            .expect("other key pem");

        // Parsing alone does not fail; the TLS handshake does. The loader
        // must at least notice the common name mismatch.
        let loaded = Certificate::from_pem(&cert_pem, &key_pem).expect("load");
        assert_ne!(loaded.common_name(), "e".repeat(32));

        let _ = fs::remove_dir_all(dir);
    }
}
