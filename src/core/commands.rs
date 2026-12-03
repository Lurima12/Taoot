// SPDX-License-Identifier: GPL-3.0-or-later

//! Predefined commands (M11, CR-18/CR-19/CR-20).
//!
//! Two lists:
//! * **On the phone** — shell lines sent to the phone over `adb shell`
//!   (laptop -> phone).
//! * **On this computer** — commands offered to the paired phone through the
//!   KDE Connect RunCommand plugin; when the phone runs one it is executed
//!   here (phone -> laptop).
//!
//! Notes for the second list are command lines, not shell scripts: they are
//! split into an argument vector with [`crate::core::options::split_raw_args`]
//! and executed without a shell, so pipes, redirection and `$VAR` do not work
//! (C3: never `sh -c`).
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
    /// Commands that run on the phone over adb.
    entries: Vec<CommandEntry>,
    /// Commands offered to the phone and run on this computer.
    offered: Vec<CommandEntry>,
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

    pub fn offered(&self) -> &[CommandEntry] {
        &self.offered
    }

    pub fn add_offered(&mut self, name: String, command: String) {
        self.offered.push(CommandEntry { name, command });
    }

    pub fn remove_offered_matching(&mut self, name: &str, command: &str) {
        if let Some(index) = self
            .offered
            .iter()
            .position(|entry| entry.name == name && entry.command == command)
        {
            self.offered.remove(index);
        }
    }

    /// Find an offered command by the key the phone sends back, which is a
    /// hash of the entry so reordering the list does not move the key.
    pub fn find_offered(&self, key: &str) -> Option<CommandEntry> {
        self.offered
            .iter()
            .find(|entry| entry_key(entry) == key)
            .cloned()
    }

    /// The RunCommand `commandList` value: a JSON *string* mapping each key to
    /// `{name, command}`, exactly what KDE's plugin sends
    /// (`RunCommandPlugin::sendConfig`).
    pub fn offered_list_json(&self) -> String {
        let map = self
            .offered
            .iter()
            .fold(serde_json::Map::new(), |mut map, entry| {
                map.insert(
                    entry_key(entry),
                    serde_json::json!({"name": entry.name, "command": entry.command}),
                );
                map
            });
        serde_json::Value::Object(map).to_string()
    }

    fn load_from(path: &Path) -> Option<Self> {
        let key_file = KeyFile::new();
        key_file
            .load_from_file(path, glib::KeyFileFlags::NONE)
            .ok()?;

        Some(Self {
            entries: read_list(&key_file, "commands"),
            offered: read_list(&key_file, "desktop"),
        })
    }

    fn save_to(&self, path: &Path) -> std::io::Result<()> {
        let key_file = KeyFile::new();
        write_list(&key_file, "commands", &self.entries);
        write_list(&key_file, "desktop", &self.offered);

        if let Some(parent) = path.parent() {
            fs::create_dir_all(parent)?;
        }

        fs::write(path, key_file.to_data())
    }
}

/// FNV-1a over name and command: stable while the entry itself is unchanged,
/// and useless to guess for anything else.
pub fn entry_key(entry: &CommandEntry) -> String {
    let mut hash: u64 = 0xcbf2_9ce4_8422_2325;
    for byte in entry.name.bytes().chain([0]).chain(entry.command.bytes()) {
        hash ^= u64::from(byte);
        hash = hash.wrapping_mul(0x0000_0100_0000_01b3);
    }
    format!("{hash:016x}")
}

fn read_list(key_file: &KeyFile, group: &str) -> Vec<CommandEntry> {
    let count = key_file.integer(group, "count").unwrap_or(0).max(0) as usize;
    let mut entries = Vec::with_capacity(count);
    for index in 0..count {
        let name = key_file
            .string(group, &format!("name_{index}"))
            .unwrap_or_default()
            .to_string();
        let command = key_file
            .string(group, &format!("line_{index}"))
            .unwrap_or_default()
            .to_string();
        entries.push(CommandEntry { name, command });
    }
    entries
}

fn write_list(key_file: &KeyFile, group: &str, entries: &[CommandEntry]) {
    key_file.set_integer(group, "count", entries.len() as i32);
    for (index, entry) in entries.iter().enumerate() {
        key_file.set_string(group, &format!("name_{index}"), &entry.name);
        key_file.set_string(group, &format!("line_{index}"), &entry.command);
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
        commands.add_offered("Lock screen".to_owned(), "loginctl lock-session".to_owned());

        commands.save_to(&path).expect("save");
        let loaded = Commands::load_from(&path).expect("load");

        assert_eq!(commands, loaded);
        assert_eq!(loaded.entries()[1].name, "Lock");
        assert_eq!(loaded.offered()[0].command, "loginctl lock-session");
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
    fn offered_entries_are_found_by_their_key() {
        let mut commands = Commands::default();
        commands.add_offered(
            "Open browser".to_owned(),
            "xdg-open https://gnome.org".to_owned(),
        );
        commands.add_offered("Lock".to_owned(), "loginctl lock-session".to_owned());

        let key = entry_key(&commands.offered()[1]);
        assert_eq!(commands.find_offered(&key).expect("found").name, "Lock");
        assert!(commands.find_offered("deadbeef").is_none());

        // Reordering must not change a key.
        let mut reordered = Commands::default();
        reordered.add_offered("Lock".to_owned(), "loginctl lock-session".to_owned());
        assert_eq!(entry_key(&reordered.offered()[0]), key);
    }

    #[test]
    fn the_offered_list_is_a_json_string() {
        let mut commands = Commands::default();
        commands.add_offered("Lock".to_owned(), "loginctl lock-session".to_owned());

        let json = commands.offered_list_json();
        let parsed: serde_json::Value = serde_json::from_str(&json).expect("valid json");
        let key = entry_key(&commands.offered()[0]);
        assert_eq!(parsed[&key]["name"], "Lock");
        assert_eq!(parsed[&key]["command"], "loginctl lock-session");
    }

    #[test]
    fn a_missing_file_means_no_commands() {
        let path = temp_path("missing");
        let _ = fs::remove_file(&path);

        assert!(Commands::load_from(&path).is_none());
    }
}
