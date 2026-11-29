// SPDX-License-Identifier: GPL-3.0-or-later

use gettextrs::{
    bind_textdomain_codeset, bindtextdomain, setlocale, textdomain, LocaleCategory,
};

use crate::config;

/// Wire gettext up once, before any UI string is created.
///
/// UI text is English only in v1, but every user-visible string goes through
/// `gettext()` so translations can be added later without touching the UI code.
pub fn init() {
    // SAFETY: called once at startup, before any other thread exists, as
    // setlocale(3) requires.
    let _ = unsafe { setlocale(LocaleCategory::LcAll, "") };
    let _ = bindtextdomain(config::GETTEXT_PACKAGE, "/app/share/locale");
    let _ = bind_textdomain_codeset(config::GETTEXT_PACKAGE, "UTF-8");
    let _ = textdomain(config::GETTEXT_PACKAGE);
}
