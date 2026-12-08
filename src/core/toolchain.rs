// SPDX-License-Identifier: GPL-3.0-or-later

//! Locating and inspecting the external tools Taoot drives (scrcpy and adb).
//!
//! This module must stay free of GTK imports; the UI calls into it from a
//! worker thread and receives plain data back.

use std::fmt;
use std::path::{Path, PathBuf};
use std::process::Command;

/// adb server port (decision D7, revised in M2).
///
/// The first plan used a private port (5038) to stay out of the way of a host
/// adb server, but adb only lets one server own a USB device: with a host
/// server on 5037 running, a second server on 5038 never sees the phone. adb
/// uses 5037 by default, so Taoot shares it and lets adb replace a mismatched
/// host server. The value is set explicitly to override a stray
/// `ANDROID_ADB_SERVER_PORT` from the environment.
pub const ADB_SERVER_PORT: u16 = 5037;

/// Where Flatpak's `apply_extra` script unpacks the scrcpy release.
const FLATPAK_EXTRA_DIR: &str = "/app/extra";

#[derive(Clone, Debug)]
pub struct Toolchain {
    pub scrcpy: PathBuf,
    pub adb: PathBuf,
    pub server: PathBuf,
}

#[derive(Clone, Debug)]
pub struct ToolVersions {
    pub scrcpy: String,
    pub adb: String,
}

#[derive(Debug)]
pub enum ToolchainError {
    Missing,
    Command(String),
}

impl fmt::Display for ToolchainError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Self::Missing => write!(f, "scrcpy, adb or scrcpy-server was not found"),
            Self::Command(message) => write!(f, "{message}"),
        }
    }
}

impl Toolchain {
    /// Find the tools: an in-app update wins, then the Flatpak extra-data,
    /// then `PATH` for development runs.
    pub fn locate() -> Result<Self, ToolchainError> {
        Self::updated_tools()
            .or_else(Self::in_flatpak)
            .or_else(Self::on_path)
            .ok_or(ToolchainError::Missing)
    }

    fn updated_tools() -> Option<Self> {
        let dir = glib::user_data_dir()
            .join(crate::config::APP_ID)
            .join("tools")
            .join("current");
        Self::from_dir(&dir)
    }

    fn in_flatpak() -> Option<Self> {
        Self::from_dir(Path::new(FLATPAK_EXTRA_DIR))
    }

    fn from_dir(dir: &Path) -> Option<Self> {
        if !dir.is_dir() {
            return None;
        }

        let scrcpy = dir.join("scrcpy");
        let adb = dir.join("adb");
        let server = dir.join("scrcpy-server");

        (scrcpy.is_file() && adb.is_file() && server.is_file()).then_some(Self {
            scrcpy,
            adb,
            server,
        })
    }

    fn on_path() -> Option<Self> {
        let scrcpy = find_in_path("scrcpy")?;
        let adb = find_in_path("adb")?;

        let server = std::env::var_os("SCRCPY_SERVER_PATH")
            .map(PathBuf::from)
            .filter(|path| path.is_file())
            .or_else(|| {
                scrcpy
                    .parent()
                    .map(|dir| dir.join("scrcpy-server"))
                    .filter(|path| path.is_file())
            })?;

        Some(Self {
            scrcpy,
            adb,
            server,
        })
    }

    /// First line of `scrcpy --version` and `adb version`.
    pub fn versions(&self) -> Result<ToolVersions, ToolchainError> {
        Ok(ToolVersions {
            scrcpy: version_of(&self.scrcpy, "--version")?,
            adb: version_of(&self.adb, "version")?,
        })
    }

    /// Point a child process at the bundled tools and the shared adb port.
    ///
    /// scrcpy reads `ADB` and `SCRCPY_SERVER_PATH`; both scrcpy and adb read
    /// `ANDROID_ADB_SERVER_PORT`.
    ///
    /// `HOME` is redirected to a private, writable directory because adb keeps
    /// its RSA key in `$HOME/.android/adbkey`. Flatpak hides the real home from
    /// the sandbox, so without this adb could not persist the key and every
    /// server start generated a new one, asking the phone to authorise it
    /// again. The key lives under the app's data directory and is never
    /// committed.
    pub fn configure(&self, command: &mut Command) {
        command
            .env("ADB", &self.adb)
            .env("SCRCPY_SERVER_PATH", &self.server)
            .env("ANDROID_ADB_SERVER_PORT", ADB_SERVER_PORT.to_string());

        let home = adb_home();
        let _ = std::fs::create_dir_all(&home);
        command.env("HOME", home);
    }
}

/// Private home for adb, so its RSA key survives server restarts.
///
/// Flatpak gives the app a writable data directory but hides the real home,
/// which is where adb would otherwise keep `~/.android/adbkey`.
fn adb_home() -> PathBuf {
    glib::user_data_dir()
        .join(crate::config::APP_ID)
        .join("adb-home")
}

fn find_in_path(name: &str) -> Option<PathBuf> {
    let path = std::env::var_os("PATH")?;
    std::env::split_paths(&path)
        .map(|dir| dir.join(name))
        .find(|candidate| candidate.is_file())
}

fn version_of(exe: &Path, arg: &str) -> Result<String, ToolchainError> {
    let output = Command::new(exe)
        .arg(arg)
        .output()
        .map_err(|err| ToolchainError::Command(format!("{}: {err}", exe.display())))?;

    if !output.status.success() {
        return Err(ToolchainError::Command(format!(
            "{} exited with {}",
            exe.display(),
            output.status
        )));
    }

    let stdout = String::from_utf8_lossy(&output.stdout);
    let stderr = String::from_utf8_lossy(&output.stderr);
    let text = if stdout.trim().is_empty() {
        stderr
    } else {
        stdout
    };

    text.lines()
        .map(str::trim)
        .find(|line| !line.is_empty())
        .map(str::to_owned)
        .ok_or_else(|| ToolchainError::Command(format!("{} returned no version", exe.display())))
}
