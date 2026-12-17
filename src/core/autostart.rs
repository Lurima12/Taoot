// SPDX-License-Identifier: GPL-3.0-or-later

//! Start at Login through the XDG Background portal (CR-43).
//!
//! The portal owns `~/.config/autostart/<app-id>.desktop` on the host, which
//! the Flatpak sandbox cannot reach directly. `RequestBackground` takes the
//! requested `autostart` state, a `reason` and the `commandline` to launch; for
//! a Flatpak the portal rewrites that into `flatpak run --command=taoot
//! <app-id> --hidden`. The window starts hidden so the companion link runs
//! without appearing when the OS starts.
//!
//! Facts checked against xdg-desktop-portal `background.c`, its
//! `test_background.py`, and Flatpak's `xdp-app-info-flatpak.c` (PROGRESS).

use std::cell::RefCell;
use std::collections::HashMap;
use std::rc::Rc;
use std::sync::atomic::{AtomicU64, Ordering};
use std::thread;
use std::time::{Duration, Instant};

use gettextrs::gettext;
use glib::variant::{ObjectPath, StaticVariantType, ToVariant};

const PORTAL_BUS: &str = "org.freedesktop.portal.Desktop";
const PORTAL_PATH: &str = "/org/freedesktop/portal/desktop";
const BACKGROUND_INTERFACE: &str = "org.freedesktop.portal.Background";
const REQUEST_INTERFACE: &str = "org.freedesktop.portal.Request";
const HIDDEN_ARG: &str = "--hidden";
const COMMAND: &str = "taoot";

type PortalResults = HashMap<String, glib::Variant>;
type PortalResponse = (u32, PortalResults);

/// Ask the desktop to add or remove Taoot's autostart entry. Blocking; call it
/// through `gio::spawn_blocking`. Returns the portal's resulting autostart state;
/// the UI writes its preference only after this succeeds.
pub fn set_enabled(enabled: bool) -> Result<bool, String> {
    let context = glib::MainContext::new();
    context
        .with_thread_default(|| request_background(&context, enabled))
        .map_err(|_| gettext("The background portal is unavailable."))?
}

fn request_background(context: &glib::MainContext, enabled: bool) -> Result<bool, String> {
    let connection = gio::bus_get_sync(gio::BusType::Session, None::<&gio::Cancellable>)
        .map_err(|error| format!("{}: {error}", gettext("The session bus is unavailable")))?;

    let token = next_token();
    let options = options_for(enabled, &token);
    let parameters = ("", options).to_variant();
    let results = request(context, &connection, parameters, &token)?;

    let actual = results
        .get("autostart")
        .and_then(|value| value.get::<bool>())
        .ok_or_else(|| gettext("The background portal returned no autostart state."))?;
    if actual != enabled {
        return Err(if enabled {
            gettext("The desktop did not enable Start at Login.")
        } else {
            gettext("The desktop did not disable Start at Login.")
        });
    }
    Ok(actual)
}

fn options_for(enabled: bool, token: &str) -> HashMap<String, glib::Variant> {
    let mut options = HashMap::new();
    options.insert("handle_token".to_owned(), token.to_variant());
    options.insert(
        "reason".to_owned(),
        gettext("Keep Taoot running in the background so your phone stays connected.").to_variant(),
    );
    options.insert("autostart".to_owned(), enabled.to_variant());
    options.insert(
        "commandline".to_owned(),
        vec![COMMAND.to_owned(), HIDDEN_ARG.to_owned()].to_variant(),
    );
    options
}

fn request(
    context: &glib::MainContext,
    connection: &gio::DBusConnection,
    parameters: glib::Variant,
    token: &str,
) -> Result<PortalResults, String> {
    let sender = connection
        .unique_name()
        .map(|name| name.trim_start_matches(':').replace('.', "_"))
        .unwrap_or_default();
    let path = format!("/org/freedesktop/portal/desktop/request/{sender}/{token}");

    let slot: Rc<RefCell<Option<PortalResponse>>> = Rc::new(RefCell::new(None));
    let slot_for_signal = Rc::clone(&slot);
    let subscription = connection.subscribe_to_signal(
        Some(PORTAL_BUS),
        Some(REQUEST_INTERFACE),
        Some("Response"),
        Some(&path),
        None,
        gio::DBusSignalFlags::NONE,
        move |signal| {
            if let Some(response) = signal.parameters.get::<PortalResponse>() {
                *slot_for_signal.borrow_mut() = Some(response);
            }
        },
    );

    let call = connection.call_sync(
        Some(PORTAL_BUS),
        PORTAL_PATH,
        BACKGROUND_INTERFACE,
        "RequestBackground",
        Some(&parameters),
        Some(&<(ObjectPath,)>::static_variant_type()),
        gio::DBusCallFlags::NONE,
        30_000,
        None::<&gio::Cancellable>,
    );
    if let Err(error) = call {
        return Err(format!(
            "{}: {error}",
            gettext("The background portal failed")
        ));
    }

    let deadline = Instant::now() + Duration::from_secs(60);
    while slot.borrow().is_none() {
        if Instant::now() >= deadline {
            return Err(gettext("The background portal did not answer."));
        }
        while context.iteration(false) {}
        thread::sleep(Duration::from_millis(5));
    }
    drop(subscription);

    match slot.borrow_mut().take() {
        Some((0, results)) => Ok(results),
        Some((1, _)) => Err(gettext("The request was cancelled.")),
        Some((code, _)) => Err(format!(
            "{} ({code})",
            gettext("The background portal refused the request")
        )),
        None => Err(gettext("The background portal did not answer.")),
    }
}

fn next_token() -> String {
    static COUNTER: AtomicU64 = AtomicU64::new(0);
    format!(
        "taoot_autostart_{}_{}",
        std::process::id(),
        COUNTER.fetch_add(1, Ordering::Relaxed)
    )
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn asks_the_portal_to_enable_hidden_start() {
        let options = options_for(true, "taoot_token");
        assert_eq!(
            options
                .get("autostart")
                .and_then(|value| value.get::<bool>()),
            Some(true)
        );
        assert_eq!(
            options
                .get("handle_token")
                .and_then(|value| value.get::<String>()),
            Some("taoot_token".to_owned())
        );

        let reason = options
            .get("reason")
            .and_then(|value| value.get::<String>())
            .expect("reason");
        assert!(!reason.is_empty());
        assert!(reason.chars().count() <= 256);

        let commandline = options
            .get("commandline")
            .and_then(|value| value.get::<Vec<String>>())
            .expect("commandline");
        assert_eq!(commandline, vec!["taoot", "--hidden"]);
        assert!(commandline.len() <= 100);
        assert!(!commandline[0].starts_with(' '));
        assert!(!commandline[0].starts_with('-'));
        assert!(commandline[0].chars().count() <= 256);
    }

    #[test]
    fn asks_the_portal_to_disable_start() {
        let options = options_for(false, "taoot_token");
        assert_eq!(
            options
                .get("autostart")
                .and_then(|value| value.get::<bool>()),
            Some(false)
        );
    }

    #[test]
    fn tokens_are_path_safe_and_unique() {
        let first = next_token();
        let second = next_token();
        assert_ne!(first, second);
        assert!(
            first
                .chars()
                .all(|character| character.is_ascii_alphanumeric() || character == '_')
        );
    }
}
