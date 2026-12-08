// SPDX-License-Identifier: GPL-3.0-or-later

//! Clipboard history (M11 follow-up).
//!
//! Tumbu only sees texts that pass through it: phone -> computer clipboard
//! events, texts sent from here, and copies made from the list. It is not a
//! system-wide clipboard manager: reading every desktop copy is not reliable
//! on Wayland, so claiming it would be dishonest.
//!
//! The list lives in memory. Persisting it is opt-in because clipboard text
//! often contains passwords and one-time codes; turning the switch off removes
//! the stored file. Core stays free of GTK.

use std::fs;
use std::path::{Path, PathBuf};

use serde::{Deserialize, Serialize};

/// Enough to go back a few days without letting the file grow without bound.
pub const MAX_ENTRIES: usize = 50;

#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum ClipboardSource {
    /// Arrived from the phone.
    Phone,
    /// Sent from this computer to the phone.
    Computer,
    /// Copied again from the history.
    History,
}

#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct ClipboardEntry {
    pub text: String,
    pub source: ClipboardSource,
    /// Milliseconds since the Unix epoch.
    pub time_ms: i64,
}

#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct ClipboardHistory {
    entries: Vec<ClipboardEntry>,
    keep: bool,
}

#[derive(Serialize, Deserialize)]
struct Stored {
    keep: bool,
    entries: Vec<ClipboardEntry>,
}

impl ClipboardHistory {
    pub fn load() -> Self {
        Self::load_from(&settings_path())
    }

    pub fn load_from(path: &Path) -> Self {
        let Ok(text) = fs::read_to_string(path) else {
            return Self::default();
        };
        let Ok(stored) = serde_json::from_str::<Stored>(&text) else {
            return Self::default();
        };
        if !stored.keep {
            return Self::default();
        }
        let entries: Vec<ClipboardEntry> = stored
            .entries
            .into_iter()
            .filter(|entry| !entry.text.is_empty())
            .take(MAX_ENTRIES)
            .collect();
        Self {
            entries,
            keep: true,
        }
    }

    pub fn entries(&self) -> &[ClipboardEntry] {
        &self.entries
    }

    pub fn keep(&self) -> bool {
        self.keep
    }

    /// Add a text to the front. An identical older entry is removed first, so
    /// the list never shows the same clipboard twice.
    pub fn add(&mut self, text: &str, source: ClipboardSource) {
        if text.trim().is_empty() {
            return;
        }
        let text = text.trim_end_matches(['\r', '\n']);
        self.entries.retain(|entry| entry.text != text);
        self.entries.insert(
            0,
            ClipboardEntry {
                text: text.to_owned(),
                source,
                time_ms: now_millis(),
            },
        );
        self.entries.truncate(MAX_ENTRIES);
        self.save();
    }

    pub fn remove(&mut self, index: usize) {
        if index < self.entries.len() {
            self.entries.remove(index);
            self.save();
        }
    }

    pub fn clear(&mut self) {
        self.entries.clear();
        self.save();
    }

    /// Persistence is opt-in. Switching it off deletes the file but leaves the
    /// current session's list alone; switching it on stores what is there now.
    pub fn set_keep(&mut self, keep: bool) {
        self.set_keep_at(&settings_path(), keep);
    }

    fn set_keep_at(&mut self, path: &Path, keep: bool) {
        self.keep = keep;
        if keep {
            self.save_to(path);
        } else {
            let _ = fs::remove_file(path);
        }
    }

    fn save(&self) {
        self.save_to(&settings_path());
    }

    fn save_to(&self, path: &Path) {
        if !self.keep {
            return;
        }
        if let Some(parent) = path.parent() {
            let _ = fs::create_dir_all(parent);
        }
        let stored = Stored {
            keep: true,
            entries: self.entries.clone(),
        };
        if let Ok(text) = serde_json::to_string_pretty(&stored) {
            let _ = fs::write(path, text);
        }
    }
}

fn now_millis() -> i64 {
    std::time::SystemTime::now()
        .duration_since(std::time::UNIX_EPOCH)
        .map(|duration| duration.as_millis() as i64)
        .unwrap_or(0)
}

fn settings_path() -> PathBuf {
    glib::user_config_dir()
        .join(crate::config::APP_ID)
        .join("clipboard.json")
}

#[cfg(test)]
mod tests {
    use super::*;

    fn history() -> ClipboardHistory {
        ClipboardHistory::default()
    }

    #[test]
    fn adds_newest_first_and_deduplicates() {
        let mut history = history();
        history.add("one", ClipboardSource::Phone);
        history.add("two", ClipboardSource::Computer);
        history.add("one", ClipboardSource::History);

        assert_eq!(history.entries().len(), 2);
        assert_eq!(history.entries()[0].text, "one");
        assert_eq!(history.entries()[0].source, ClipboardSource::History);
        assert_eq!(history.entries()[1].text, "two");
    }

    #[test]
    fn caps_the_list() {
        let mut history = history();
        for index in 0..MAX_ENTRIES + 5 {
            history.add(&format!("entry {index}"), ClipboardSource::Phone);
        }
        assert_eq!(history.entries().len(), MAX_ENTRIES);
        assert!(
            history.entries()[0]
                .text
                .ends_with(&format!("{}", MAX_ENTRIES + 4))
        );
    }

    #[test]
    fn ignores_empty_text_and_trailing_newlines() {
        let mut history = history();
        history.add("\n \n", ClipboardSource::Phone);
        assert!(history.entries().is_empty());

        history.add("hello\n", ClipboardSource::Phone);
        assert_eq!(history.entries()[0].text, "hello");
    }

    #[test]
    fn persists_only_when_opted_in() {
        let path =
            std::env::temp_dir().join(format!("tumbu-clipboard-test-{}.json", std::process::id()));
        let _ = fs::remove_file(&path);

        let mut history = history();
        history.add("secret", ClipboardSource::Phone);
        history.set_keep_at(&path, true);
        assert!(path.exists());

        let loaded = ClipboardHistory::load_from(&path);
        assert_eq!(loaded.entries(), history.entries());
        assert!(loaded.keep());

        history.set_keep_at(&path, false);
        assert!(!path.exists());
        assert!(!history.keep());
    }
}
