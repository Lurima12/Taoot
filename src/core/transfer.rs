// SPDX-License-Identifier: GPL-3.0-or-later

//! Drag-and-drop transfer planning (M7, CR-11).
//!
//! APKs install; every other file or folder is pushed to the phone. Paths are
//! argument-vector elements, never shell strings.

use std::path::{Path, PathBuf};
use std::process::{Command, Stdio};

use crate::core::toolchain::Toolchain;

pub const DEFAULT_DESTINATION: &str = "/sdcard/Download";

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct InstallFlags {
    pub replace: bool,
    pub downgrade: bool,
    pub grant: bool,
    pub test: bool,
}

impl Default for InstallFlags {
    fn default() -> Self {
        Self {
            replace: true,
            downgrade: false,
            grant: false,
            test: false,
        }
    }
}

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

pub fn install_args(serial: &str, apk: &Path, flags: InstallFlags) -> Vec<String> {
    let mut args = vec!["-s".to_owned(), serial.to_owned(), "install".to_owned()];
    if flags.replace {
        args.push("-r".to_owned());
    }
    if flags.downgrade {
        args.push("-d".to_owned());
    }
    if flags.grant {
        args.push("-g".to_owned());
    }
    if flags.test {
        args.push("-t".to_owned());
    }
    args.push(apk.display().to_string());
    args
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

/// Run one queued item. Blocking; call it on `gio::spawn_blocking`.
pub fn execute(
    toolchain: &Toolchain,
    serial: &str,
    item: &TransferItem,
    install_flags: InstallFlags,
) -> Result<String, String> {
    match item.kind {
        TransferKind::InstallApk => run(
            toolchain,
            &install_args(serial, &item.source, install_flags),
        ),
        TransferKind::Push => {
            run(toolchain, &mkdir_args(serial, &item.destination))?;
            run(
                toolchain,
                &push_args(serial, &item.source, &item.destination),
            )
        }
    }
}

fn run(toolchain: &Toolchain, args: &[String]) -> Result<String, String> {
    let mut command = Command::new(&toolchain.adb);
    command
        .args(args)
        .stdin(Stdio::null())
        .stdout(Stdio::piped())
        .stderr(Stdio::piped());
    toolchain.configure(&mut command);

    let output = command
        .output()
        .map_err(|err| format!("{}: {err}", toolchain.adb.display()))?;
    let stdout = String::from_utf8_lossy(&output.stdout).trim().to_owned();
    let stderr = String::from_utf8_lossy(&output.stderr).trim().to_owned();

    if output.status.success() {
        Ok(if stdout.is_empty() {
            "Done".to_owned()
        } else {
            stdout
        })
    } else if stderr.is_empty() {
        Err(format!("adb exited with {}", output.status))
    } else {
        Err(stderr)
    }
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
            install_args("ABC123", Path::new("/tmp/app.apk"), InstallFlags::default()),
            vec!["-s", "ABC123", "install", "-r", "/tmp/app.apk"]
        );
        assert_eq!(
            install_args(
                "ABC123",
                Path::new("app.apk"),
                InstallFlags {
                    replace: true,
                    downgrade: true,
                    grant: true,
                    test: true,
                }
            ),
            vec!["-s", "ABC123", "install", "-r", "-d", "-g", "-t", "app.apk"]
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
