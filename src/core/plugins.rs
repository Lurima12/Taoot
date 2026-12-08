// SPDX-License-Identifier: GPL-3.0-or-later

//! Companion plugin switches (M11).
//!
//! A plugin that is off must stop its work, not just hide a widget: the
//! sidebar poller skips its command and the landing page shows it as off.
//! Until the KDE Connect link exists (CR-19) the settings only gate what adb
//! can provide; the link advertises the same set of capabilities later.
//!
//! The settings live in a small key file under the user config directory.
//! Core stays free of GTK imports.

use std::fs;
use std::path::{Path, PathBuf};

use glib::KeyFile;

/// One companion capability the user can switch off.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Plugin {
    Battery,
    Connectivity,
    Notifications,
    Clipboard,
    Telephony,
    Commands,
    Messages,
    FindPhone,
    Share,
    RemoteInput,
    Presentation,
    Multimedia,
}

impl Plugin {
    pub const ALL: [Self; 12] = [
        Self::Battery,
        Self::Connectivity,
        Self::Notifications,
        Self::Clipboard,
        Self::Telephony,
        Self::Commands,
        Self::Messages,
        Self::FindPhone,
        Self::Share,
        Self::RemoteInput,
        Self::Presentation,
        Self::Multimedia,
    ];

    /// Stable key file name; never translated.
    pub fn key(self) -> &'static str {
        match self {
            Self::Battery => "battery",
            Self::Connectivity => "connectivity",
            Self::Notifications => "notifications",
            Self::Clipboard => "clipboard",
            Self::Telephony => "telephony",
            Self::Commands => "commands",
            Self::Messages => "messages",
            Self::FindPhone => "find_phone",
            Self::Share => "share",
            Self::RemoteInput => "remote_input",
            Self::Presentation => "presentation",
            Self::Multimedia => "multimedia",
        }
    }
}

/// Plugin switches with the prototype's defaults: everything on except
/// remote input, which needs an explicit opt-in.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Plugins {
    battery: bool,
    connectivity: bool,
    notifications: bool,
    clipboard: bool,
    telephony: bool,
    commands: bool,
    messages: bool,
    find_phone: bool,
    share: bool,
    remote_input: bool,
    presentation: bool,
    multimedia: bool,
}

impl Default for Plugins {
    fn default() -> Self {
        Self {
            battery: true,
            connectivity: true,
            notifications: true,
            clipboard: true,
            telephony: true,
            commands: true,
            messages: true,
            find_phone: true,
            share: true,
            remote_input: false,
            presentation: true,
            multimedia: true,
        }
    }
}

impl Plugins {
    /// Load the saved switches, falling back to the defaults.
    pub fn load() -> Self {
        Self::load_from(&settings_path()).unwrap_or_default()
    }

    /// Save the switches; a failure leaves the defaults for the next start.
    pub fn save(&self) {
        let _ = self.save_to(&settings_path());
    }

    pub fn is_enabled(&self, plugin: Plugin) -> bool {
        match plugin {
            Plugin::Battery => self.battery,
            Plugin::Connectivity => self.connectivity,
            Plugin::Notifications => self.notifications,
            Plugin::Clipboard => self.clipboard,
            Plugin::Telephony => self.telephony,
            Plugin::Commands => self.commands,
            Plugin::Messages => self.messages,
            Plugin::FindPhone => self.find_phone,
            Plugin::Share => self.share,
            Plugin::RemoteInput => self.remote_input,
            Plugin::Presentation => self.presentation,
            Plugin::Multimedia => self.multimedia,
        }
    }

    pub fn set_enabled(&mut self, plugin: Plugin, enabled: bool) {
        match plugin {
            Plugin::Battery => self.battery = enabled,
            Plugin::Connectivity => self.connectivity = enabled,
            Plugin::Notifications => self.notifications = enabled,
            Plugin::Clipboard => self.clipboard = enabled,
            Plugin::Telephony => self.telephony = enabled,
            Plugin::Commands => self.commands = enabled,
            Plugin::Messages => self.messages = enabled,
            Plugin::FindPhone => self.find_phone = enabled,
            Plugin::Share => self.share = enabled,
            Plugin::RemoteInput => self.remote_input = enabled,
            Plugin::Presentation => self.presentation = enabled,
            Plugin::Multimedia => self.multimedia = enabled,
        }
    }

    fn load_from(path: &Path) -> Option<Self> {
        let key_file = KeyFile::new();
        key_file
            .load_from_file(path, glib::KeyFileFlags::NONE)
            .ok()?;

        let mut plugins = Self::default();
        for plugin in Plugin::ALL {
            if let Ok(value) = key_file.boolean("plugins", plugin.key()) {
                plugins.set_enabled(plugin, value);
            }
        }

        Some(plugins)
    }

    fn save_to(&self, path: &Path) -> std::io::Result<()> {
        let key_file = KeyFile::new();
        for plugin in Plugin::ALL {
            key_file.set_boolean("plugins", plugin.key(), self.is_enabled(plugin));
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
        .join("plugins.conf")
}

#[cfg(test)]
mod tests {
    use super::*;

    fn temp_path(name: &str) -> PathBuf {
        std::env::temp_dir().join(format!("tumbu-plugins-{}-{name}.conf", std::process::id()))
    }

    #[test]
    fn defaults_follow_the_approved_prototype() {
        let plugins = Plugins::default();
        assert!(plugins.is_enabled(Plugin::Battery));
        assert!(plugins.is_enabled(Plugin::FindPhone));
        assert!(!plugins.is_enabled(Plugin::RemoteInput));
    }

    #[test]
    fn round_trip_keeps_every_switch() {
        let path = temp_path("round-trip");
        let mut plugins = Plugins::default();
        plugins.set_enabled(Plugin::Battery, false);
        plugins.set_enabled(Plugin::Notifications, false);
        plugins.set_enabled(Plugin::RemoteInput, true);

        plugins.save_to(&path).expect("save");
        let loaded = Plugins::load_from(&path).expect("load");

        assert_eq!(plugins, loaded);
        let _ = fs::remove_file(path);
    }

    #[test]
    fn a_partial_file_keeps_the_other_defaults() {
        let path = temp_path("partial");
        let key_file = KeyFile::new();
        key_file.set_boolean("plugins", "clipboard", false);
        fs::write(&path, key_file.to_data()).expect("write");

        let loaded = Plugins::load_from(&path).expect("load");

        assert!(!loaded.is_enabled(Plugin::Clipboard));
        assert!(loaded.is_enabled(Plugin::Telephony));
        let _ = fs::remove_file(path);
    }

    #[test]
    fn a_missing_file_means_defaults() {
        let path = temp_path("missing");
        let _ = fs::remove_file(&path);

        assert!(Plugins::load_from(&path).is_none());
    }
}
