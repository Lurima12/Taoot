// SPDX-License-Identifier: GPL-3.0-or-later

//! Drag-and-drop transfer planning (M7, CR-11).
//!
//! APKs install; every other file or folder is pushed to the phone. Paths are
//! argument-vector elements, never shell strings.

// The drop overlay wires these in the next M7 slice; keep clippy green until then.
#![allow(dead_code)]

use std::path::{Path, PathBuf};

pub const DEFAULT_DESTINATION: &str = "/sdcard/Download";

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum TransferKind {
    InstallApk,
    Push,
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct TransferItem {
    pub source: PathBuf,
    pub kind: TransferKind,
    pub destination: String,
}

/// The drop rule: case-insensitive `.apk` installs; anything else copies.
pub fn classify(path: &Path) -> TransferKind {
    let is_apk = path
        .extension()
        .and_then(|extension| extension.to_str())
        .is_some_and(|extension| extension.eq_ignore_ascii_case("apk"));

    if is_apk {
        TransferKind::InstallApk
    } else {
        TransferKind::Push
    }
}

pub fn plan(paths: &[PathBuf], destination: &str) -> Vec<TransferItem> {
    let destination = destination.trim();
    let destination = if destination.is_empty() {
        DEFAULT_DESTINATION
    } else {
        destination
    };

    paths
        .iter()
        .map(|source| TransferItem {
            source: source.clone(),
            kind: classify(source),
            destination: destination.to_owned(),
        })
        .collect()
}

pub fn install_args(serial: &str, apk: &Path) -> Vec<String> {
    vec![
        "-s".to_owned(),
        serial.to_owned(),
        "install".to_owned(),
        "-r".to_owned(),
        apk.display().to_string(),
    ]
}

pub fn push_args(serial: &str, source: &Path, destination: &str) -> Vec<String> {
    vec![
        "-s".to_owned(),
        serial.to_owned(),
        "push".to_owned(),
        source.display().to_string(),
        destination.to_owned(),
    ]
}

/// `mkdir -p` before a push, so an arbitrary destination ends up as a folder.
pub fn mkdir_args(serial: &str, destination: &str) -> Vec<String> {
    vec![
        "-s".to_owned(),
        serial.to_owned(),
        "shell".to_owned(),
        "mkdir".to_owned(),
        "-p".to_owned(),
        destination.to_owned(),
    ]
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn classifies_apks_case_insensitively_and_pushes_the_rest() {
        assert_eq!(classify(Path::new("app.apk")), TransferKind::InstallApk);
        assert_eq!(classify(Path::new("APP.APK")), TransferKind::InstallApk);
        assert_eq!(classify(Path::new("photo.jpg")), TransferKind::Push);
        assert_eq!(classify(Path::new("folder")), TransferKind::Push);
    }

    #[test]
    fn plans_a_mixed_drop_with_the_default_destination() {
        let items = plan(
            &[PathBuf::from("app.apk"), PathBuf::from("clip.mp4")],
            "   ",
        );

        assert_eq!(items.len(), 2);
        assert_eq!(items[0].kind, TransferKind::InstallApk);
        assert_eq!(items[1].kind, TransferKind::Push);
        assert!(
            items
                .iter()
                .all(|item| item.destination == DEFAULT_DESTINATION)
        );
    }

    #[test]
    fn builds_install_push_and_mkdir_arguments() {
        assert_eq!(
            install_args("ABC123", Path::new("/tmp/app.apk")),
            vec!["-s", "ABC123", "install", "-r", "/tmp/app.apk"]
        );
        assert_eq!(
            push_args("ABC123", Path::new("/tmp/photo.jpg"), "/sdcard/Download"),
            vec!["-s", "ABC123", "push", "/tmp/photo.jpg", "/sdcard/Download"]
        );
        assert_eq!(
            mkdir_args("ABC123", "/sdcard/Download"),
            vec!["-s", "ABC123", "shell", "mkdir", "-p", "/sdcard/Download"]
        );
    }
}
