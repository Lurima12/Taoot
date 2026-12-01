// SPDX-License-Identifier: GPL-3.0-or-later

//! Predefined phone commands (M11, CR-18).
//!
//! The user manages a small list of named shell commands. Running them needs
//! the KDE Connect link (CR-19); until then the list is still real: adding and
//! removing entries persists across restarts.
//!
//! Stored in a key file under the user config directory. Core stays free of
//! GTK imports.

use std::fs;
use std::path::{Path, PathBuf};

use glib::KeyFile;

#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct CommandEntry {
    pub name: String,
    pub command: String,
}

#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct Commands {
    entries: Vec<CommandEntry>,
}

impl Commands {
    pub fn load() -> Self {
        Self::load_from(&settings_path()).unwrap_or_default()
    }

    pub fn save(&self) {
        let _ = self.save_to(&settings_path());
    }

    pub fn entries(&self) -> &[CommandEntry] {
        &self.entries
    }

    pub fn add(&mut self, name: String, command: String) {
        self.entries.push(CommandEntry { name, command });
    }

    /// Remove the first entry matching both fields; row widgets keep their
    /// own copy, so this stays correct after other rows are deleted.
    pub fn remove_matching(&mut self, name: &str, command: &str) {
        if let Some(index) = self
            .entries
            .iter()
            .position(|entry| entry.name == name && entry.command == command)
        {
            self.entries.remove(index);
        }
    }

    fn load_from(path: &Path) -> Option<Self> {
        let key_file = KeyFile::new();
        key_file
            .load_from_file(path, glib::KeyFileFlags::NONE)
            .ok()?;

        let count = key_file.integer("commands", "count").unwrap_or(0).max(0) as usize;
        let mut entries = Vec::with_capacity(count);
        for index in 0..count {
            let name = key_file
                .string("commands", &format!("name_{index}"))
                .unwrap_or_default()
                .to_string();
            let command = key_file
                .string("commands", &format!("line_{index}"))
                .unwrap_or_default()
                .to_string();
            entries.push(CommandEntry { name, command });
        }

        Some(Self { entries })
    }

    fn save_to(&self, path: &Path) -> std::io::Result<()> {
        let key_file = KeyFile::new();
        key_file.set_integer("commands", "count", self.entries.len() as i32);
        for (index, entry) in self.entries.iter().enumerate() {
            key_file.set_string("commands", &format!("name_{index}"), &entry.name);
            key_file.set_string("commands", &format!("line_{index}"), &entry.command);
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
        .join("commands.conf")
}

#[cfg(test)]
mod tests {
    use super::*;

    fn temp_path(name: &str) -> PathBuf {
        std::env::temp_dir().join(format!("tumbu-commands-{}-{name}.conf", std::process::id()))
    }

    #[test]
    fn round_trip_keeps_names_and_commands() {
        let path = temp_path("round-trip");
        let mut commands = Commands::default();
        commands.add("Home".to_owned(), "input keyevent KEYCODE_HOME".to_owned());
        commands.add("Lock".to_owned(), "input keyevent 26".to_owned());

        commands.save_to(&path).expect("save");
        let loaded = Commands::load_from(&path).expect("load");

        assert_eq!(commands, loaded);
        assert_eq!(loaded.entries()[1].name, "Lock");
        let _ = fs::remove_file(path);
    }

    #[test]
    fn remove_drops_the_entry() {
        let mut commands = Commands::default();
        commands.add("Home".to_owned(), "input keyevent KEYCODE_HOME".to_owned());
        commands.add("Lock".to_owned(), "input keyevent 26".to_owned());

        commands.remove_matching("Home", "input keyevent KEYCODE_HOME");

        assert_eq!(commands.entries().len(), 1);
        assert_eq!(commands.entries()[0].name, "Lock");
    }

    #[test]
    fn a_missing_file_means_no_commands() {
        let path = temp_path("missing");
        let _ = fs::remove_file(&path);

        assert!(Commands::load_from(&path).is_none());
    }
}
