// SPDX-License-Identifier: GPL-3.0-or-later

//! Remote input: the phone as a trackpad and keyboard (M11).
//!
//! Wire facts come from KDE Connect's mousepad plugin (`mousepadplugin.cpp`,
//! `waylandremoteinput.cpp`) and the `kdeconnect.mousepad.*` packet types:
//! `kdeconnect.mousepad.keyboardstate` tells the phone whether this side has a
//! keyboard, and `kdeconnect.mousepad.request` carries dx/dy, scroll, the
//! button flags, `key`/`specialKey` and the modifier booleans.
//!
//! Injection uses `org.freedesktop.portal.RemoteDesktop` (version 2): one
//! session with pointer + keyboard, then the `Notify*` methods. Absolute
//! pointer positions are ignored: they need a screen-cast stream, while the
//! phone's touchpad sends relative motion.
//!
//! Core stays free of GTK; gio talks to the portal and the portal session runs
//! on its own thread so a consent dialog never blocks the UI.

use std::cell::RefCell;
use std::collections::HashMap;
use std::rc::Rc;
use std::sync::atomic::{AtomicU64, Ordering};
use std::sync::mpsc::{self, Sender as CommandSender};
use std::thread::{self, JoinHandle};
use std::time::{Duration, Instant};

use async_channel::Sender;
use glib::variant::{ObjectPath, StaticVariantType, ToVariant};
use serde_json::Value;

use crate::core::kdeconnect::identity::Packet;
use crate::core::kdeconnect::plugins::{PACKET_TYPE_MOUSEPAD_REQUEST, PACKET_TYPE_PRESENTER};

const PORTAL_BUS: &str = "org.freedesktop.portal.Desktop";
const PORTAL_PATH: &str = "/org/freedesktop/portal/desktop";
const REMOTE_DESKTOP: &str = "org.freedesktop.portal.RemoteDesktop";
const REQUEST_INTERFACE: &str = "org.freedesktop.portal.Request";
const SESSION_INTERFACE: &str = "org.freedesktop.portal.Session";

type PortalResults = HashMap<String, glib::Variant>;
type PortalResponse = (u32, PortalResults);

/// Portal device types (RemoteDesktop.SelectDevices `types`).
const DEVICE_POINTER: u32 = 1;
const DEVICE_KEYBOARD: u32 = 2;

/// Linux input event codes used by the portal's keyboard calls.
const KEY_TAB: i32 = 15;
const KEY_ENTER: i32 = 28;
const KEY_LEFTCTRL: i32 = 29;
const KEY_LEFTALT: i32 = 56;
const KEY_LEFTMETA: i32 = 125;
const BTN_LEFT: i32 = 272;
const BTN_RIGHT: i32 = 273;
const BTN_MIDDLE: i32 = 274;

/// KDE's `SpecialKeysMap` (`waylandremoteinput.cpp`), index 0 invalid.
const SPECIAL_KEYS: [i32; 33] = [
    0, 14,  // 1 backspace
    15,  // 2 tab
    101, // 3 linefeed
    105, // 4 left
    103, // 5 up
    106, // 6 right
    108, // 7 down
    104, // 8 page up
    109, // 9 page down
    102, // 10 home
    107, // 11 end
    28,  // 12 enter
    111, // 13 delete
    1,   // 14 escape
    99,  // 15 sysrq
    70,  // 16 scroll lock
    29,  // 17 ctrl
    56,  // 18 alt
    42,  // 19 shift
    125, // 20 meta
    59,  // 21 F1
    60,  // 22
    61,  // 23
    62,  // 24
    63,  // 25
    64,  // 26
    65,  // 27
    66,  // 28
    67,  // 29
    68,  // 30
    87,  // 31 F11
    88,  // 32 F12
];

/// Modifier keys held around one key press.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct Modifiers {
    pub alt: bool,
    pub ctrl: bool,
    pub shift: bool,
    pub meta: bool,
}

#[derive(Clone, Debug, PartialEq)]
pub enum MousepadEvent {
    /// Relative pointer motion in pixels/fractions as the phone reports them.
    Move { dx: f64, dy: f64 },
    /// Smooth scroll (`scroll: true`), same fields as KDE's plugin.
    Scroll { dx: f64, dy: f64 },
    /// An input-event button code; press and release are separate events.
    Button { code: i32, pressed: bool },
    /// Text typed on the phone's keyboard.
    Key { text: String, modifiers: Modifiers },
    /// KDE's special-key index, mapped through `SPECIAL_KEYS`.
    Special { index: usize, modifiers: Modifiers },
}

/// Turn one `kdeconnect.mousepad.request` packet into injection events.
pub fn parse(packet: &Packet) -> Option<Vec<MousepadEvent>> {
    if packet.kind != PACKET_TYPE_MOUSEPAD_REQUEST {
        return None;
    }
    let body = &packet.body;
    let number = |key: &str| body.get(key).and_then(Value::as_f64);
    let flag = |key: &str| body.get(key).and_then(Value::as_bool).unwrap_or(false);

    let modifiers = Modifiers {
        alt: flag("alt"),
        ctrl: flag("ctrl"),
        shift: flag("shift"),
        meta: flag("super"),
    };

    let mut events = Vec::new();

    if flag("scroll") {
        if let (Some(dx), Some(dy)) = (number("dx"), number("dy")) {
            events.push(MousepadEvent::Scroll { dx, dy });
        }
    } else if let (Some(dx), Some(dy)) = (number("dx"), number("dy"))
        && (dx != 0.0 || dy != 0.0)
    {
        events.push(MousepadEvent::Move { dx, dy });
    }

    let click = |events: &mut Vec<MousepadEvent>, code: i32| {
        events.push(MousepadEvent::Button {
            code,
            pressed: true,
        });
        events.push(MousepadEvent::Button {
            code,
            pressed: false,
        });
    };

    if flag("singleclick") {
        click(&mut events, BTN_LEFT);
    }
    if flag("doubleclick") {
        click(&mut events, BTN_LEFT);
        click(&mut events, BTN_LEFT);
    }
    if flag("middleclick") {
        click(&mut events, BTN_MIDDLE);
    }
    if flag("rightclick") {
        click(&mut events, BTN_RIGHT);
    }
    if flag("singlehold") {
        events.push(MousepadEvent::Button {
            code: BTN_LEFT,
            pressed: true,
        });
    }
    if flag("singlerelease") {
        events.push(MousepadEvent::Button {
            code: BTN_LEFT,
            pressed: false,
        });
    }

    if let Some(text) = body.get("key").and_then(Value::as_str)
        && !text.is_empty()
    {
        events.push(MousepadEvent::Key {
            text: text.to_owned(),
            modifiers,
        });
    }
    if let Some(index) = body.get("specialKey").and_then(Value::as_u64)
        && index > 0
        && (index as usize) < SPECIAL_KEYS.len()
    {
        events.push(MousepadEvent::Special {
            index: index as usize,
            modifiers,
        });
    }

    if events.is_empty() {
        None
    } else {
        Some(events)
    }
}

/// Turn a `kdeconnect.presenter` packet into pointer motion. The packet only
/// carries gyroscope deltas or `stop`; slide shortcuts arrive as mousepad
/// special keys.
pub fn parse_presenter(packet: &Packet) -> Option<Vec<MousepadEvent>> {
    if packet.kind != PACKET_TYPE_PRESENTER {
        return None;
    }
    let dx = packet.body.get("dx").and_then(Value::as_f64);
    let dy = packet.body.get("dy").and_then(Value::as_f64);
    match (dx, dy) {
        (Some(dx), Some(dy)) if dx != 0.0 || dy != 0.0 => {
            Some(vec![MousepadEvent::Move { dx, dy }])
        }
        _ => None,
    }
}

/// What the UI hears while the portal session is being set up.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum SessionStatus {
    Ready,
    Failed(String),
    Closed,
}

/// A running portal session, driven from its own thread.
pub struct RemoteInput {
    commands: CommandSender<Command>,
    thread: Option<JoinHandle<()>>,
}

enum Command {
    Events(Vec<MousepadEvent>),
    Stop,
}

impl RemoteInput {
    /// Ask the portal for pointer + keyboard access. The thread reports
    /// `Ready` or `Failed` on `status`; the caller shows the consent dialog.
    pub fn start(status: Sender<SessionStatus>) -> Self {
        let (commands, receiver) = mpsc::channel();
        let thread = thread::spawn(move || run_session(receiver, status));
        Self {
            commands,
            thread: Some(thread),
        }
    }

    pub fn send(&self, events: Vec<MousepadEvent>) {
        let _ = self.commands.send(Command::Events(events));
    }

    pub fn stop(mut self) {
        let _ = self.commands.send(Command::Stop);
        if let Some(thread) = self.thread.take() {
            let _ = thread.join();
        }
    }
}

fn run_session(receiver: mpsc::Receiver<Command>, status: Sender<SessionStatus>) {
    let context = glib::MainContext::new();
    let _ = context.with_thread_default(|| session_body(&context, receiver, status));
}

fn session_body(
    context: &glib::MainContext,
    receiver: mpsc::Receiver<Command>,
    status: Sender<SessionStatus>,
) {
    let session = match open_session(context) {
        Ok(session) => session,
        Err(error) => {
            eprintln!("remote input: {error}");
            let _ = status.send_blocking(SessionStatus::Failed(error));
            return;
        }
    };
    let (connection, handle) = session;
    let _ = status.send_blocking(SessionStatus::Ready);

    while let Ok(command) = receiver.recv() {
        match command {
            Command::Events(events) => {
                for event in events {
                    inject(&connection, &handle, event);
                }
            }
            Command::Stop => break,
        }
    }

    let _ = connection.call_sync(
        Some(PORTAL_BUS),
        handle.as_ref(),
        SESSION_INTERFACE,
        "Close",
        None,
        None,
        gio::DBusCallFlags::NONE,
        1_000,
        None::<&gio::Cancellable>,
    );
    let _ = status.send_blocking(SessionStatus::Closed);
}

fn open_session(context: &glib::MainContext) -> Result<(gio::DBusConnection, ObjectPath), String> {
    let connection = gio::bus_get_sync(gio::BusType::Session, None::<&gio::Cancellable>)
        .map_err(|error| format!("The session bus is unavailable: {error}"))?;

    let mut options = HashMap::new();
    let token = next_token("session");
    // The portal emits Response on the request path derived from this token;
    // without it the wait below would never match anything.
    options.insert("handle_token".to_owned(), token.to_variant());
    options.insert(
        "session_handle_token".to_owned(),
        format!("{token}_s").to_variant(),
    );
    let results = request(
        context,
        &connection,
        "CreateSession",
        (options,).to_variant(),
        &token,
    )?;
    // xdg-desktop-portal sends `session_handle` as a string (`s`), not as an
    // object-path variant, so convert it explicitly.
    let handle = results
        .get("session_handle")
        .and_then(|value| value.get::<String>())
        .and_then(|value| ObjectPath::try_from(value).ok())
        .ok_or_else(|| "The portal returned no session handle.".to_owned())?;

    let mut options = HashMap::new();
    let token = next_token("devices");
    options.insert("handle_token".to_owned(), token.to_variant());
    options.insert(
        "types".to_owned(),
        (DEVICE_POINTER | DEVICE_KEYBOARD).to_variant(),
    );
    request(
        context,
        &connection,
        "SelectDevices",
        (handle.clone(), options).to_variant(),
        &token,
    )?;

    let mut options = HashMap::new();
    let token = next_token("start");
    options.insert("handle_token".to_owned(), token.to_variant());
    request(
        context,
        &connection,
        "Start",
        (handle.clone(), "", options).to_variant(),
        &token,
    )?;

    Ok((connection, handle))
}

fn request(
    context: &glib::MainContext,
    connection: &gio::DBusConnection,
    method: &str,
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
        REMOTE_DESKTOP,
        method,
        Some(&parameters),
        Some(&<(ObjectPath,)>::static_variant_type()),
        gio::DBusCallFlags::NONE,
        30_000,
        None::<&gio::Cancellable>,
    );
    if let Err(error) = call {
        return Err(format!("The remote desktop portal failed: {error}"));
    }

    let deadline = Instant::now() + Duration::from_secs(60);
    while slot.borrow().is_none() {
        if Instant::now() >= deadline {
            return Err("The portal did not answer.".to_owned());
        }
        while context.iteration(false) {}
        thread::sleep(Duration::from_millis(5));
    }
    drop(subscription);

    let response = slot.borrow_mut().take();
    match response {
        Some((0, results)) => Ok(results),
        Some((code, _)) => Err(format!("The portal refused the request ({code}).")),
        None => Err("The portal did not answer.".to_owned()),
    }
}

fn inject(connection: &gio::DBusConnection, session: &ObjectPath, event: MousepadEvent) {
    match event {
        MousepadEvent::Move { dx, dy } => notify(
            connection,
            "NotifyPointerMotion",
            (session.clone(), empty_options(), dx, dy).to_variant(),
        ),
        MousepadEvent::Scroll { dx, dy } => notify(
            connection,
            "NotifyPointerAxis",
            (session.clone(), empty_options(), dx, dy).to_variant(),
        ),
        MousepadEvent::Button { code, pressed } => notify(
            connection,
            "NotifyPointerButton",
            (
                session.clone(),
                empty_options(),
                code,
                if pressed { 1u32 } else { 0u32 },
            )
                .to_variant(),
        ),
        MousepadEvent::Key { text, modifiers } => {
            let pressed = key_modifiers(modifiers);
            for code in &pressed {
                keycode(connection, session, *code, true);
            }
            for character in text.chars() {
                match character {
                    '\n' => {
                        keycode(connection, session, KEY_ENTER, true);
                        keycode(connection, session, KEY_ENTER, false);
                    }
                    '\t' => {
                        keycode(connection, session, KEY_TAB, true);
                        keycode(connection, session, KEY_TAB, false);
                    }
                    character => {
                        let keysym = if (character as u32) <= 0x7f {
                            character as i32
                        } else {
                            0x0100_0000 | character as i32
                        };
                        notify(
                            connection,
                            "NotifyKeyboardKeysym",
                            (session.clone(), empty_options(), keysym, 1u32).to_variant(),
                        );
                        notify(
                            connection,
                            "NotifyKeyboardKeysym",
                            (session.clone(), empty_options(), keysym, 0u32).to_variant(),
                        );
                    }
                }
            }
            for code in pressed.iter().rev() {
                keycode(connection, session, *code, false);
            }
        }
        MousepadEvent::Special { index, modifiers } => {
            let code = SPECIAL_KEYS.get(index).copied().unwrap_or(0);
            if code == 0 {
                return;
            }
            let pressed = key_modifiers(modifiers);
            for modifier in &pressed {
                keycode(connection, session, *modifier, true);
            }
            keycode(connection, session, code, true);
            keycode(connection, session, code, false);
            for modifier in pressed.iter().rev() {
                keycode(connection, session, *modifier, false);
            }
        }
    }
}

/// Modifier keycodes to hold around a key. Shift is left to the keysym's
/// case; sending both would double it.
fn key_modifiers(modifiers: Modifiers) -> Vec<i32> {
    let mut codes = Vec::new();
    if modifiers.ctrl {
        codes.push(KEY_LEFTCTRL);
    }
    if modifiers.alt {
        codes.push(KEY_LEFTALT);
    }
    if modifiers.meta {
        codes.push(KEY_LEFTMETA);
    }
    codes
}

fn keycode(connection: &gio::DBusConnection, session: &ObjectPath, code: i32, pressed: bool) {
    notify(
        connection,
        "NotifyKeyboardKeycode",
        (
            session.clone(),
            empty_options(),
            code,
            if pressed { 1u32 } else { 0u32 },
        )
            .to_variant(),
    );
}

fn notify(connection: &gio::DBusConnection, method: &str, parameters: glib::Variant) {
    let _ = connection.call_sync(
        Some(PORTAL_BUS),
        PORTAL_PATH,
        REMOTE_DESKTOP,
        method,
        Some(&parameters),
        None,
        gio::DBusCallFlags::NONE,
        1_000,
        None::<&gio::Cancellable>,
    );
}

fn empty_options() -> HashMap<String, glib::Variant> {
    HashMap::new()
}

fn next_token(prefix: &str) -> String {
    static COUNTER: AtomicU64 = AtomicU64::new(0);
    format!(
        "tumbu_{prefix}_{}_{}",
        std::process::id(),
        COUNTER.fetch_add(1, Ordering::Relaxed)
    )
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::core::kdeconnect::plugins::PACKET_TYPE_MOUSEPAD_REQUEST;

    fn packet(body: Value) -> Packet {
        Packet::new(PACKET_TYPE_MOUSEPAD_REQUEST, body)
    }

    #[test]
    fn parses_motion_and_scroll() {
        let events = parse(&packet(serde_json::json!({"dx": 4.5, "dy": -2.0}))).expect("motion");
        assert_eq!(events, vec![MousepadEvent::Move { dx: 4.5, dy: -2.0 }]);

        let events = parse(&packet(
            serde_json::json!({"dx": 1.0, "dy": 3.0, "scroll": true}),
        ))
        .expect("scroll");
        assert_eq!(events, vec![MousepadEvent::Scroll { dx: 1.0, dy: 3.0 }]);
    }

    #[test]
    fn parses_clicks_and_hold() {
        let events = parse(&packet(serde_json::json!({"singleclick": true}))).expect("click");
        assert_eq!(
            events,
            vec![
                MousepadEvent::Button {
                    code: BTN_LEFT,
                    pressed: true
                },
                MousepadEvent::Button {
                    code: BTN_LEFT,
                    pressed: false
                }
            ]
        );

        let events = parse(&packet(serde_json::json!({"singlehold": true}))).expect("hold");
        assert_eq!(
            events,
            vec![MousepadEvent::Button {
                code: BTN_LEFT,
                pressed: true
            }]
        );
    }

    #[test]
    fn parses_text_special_keys_and_modifiers() {
        let events = parse(&packet(
            serde_json::json!({"key": "hi", "ctrl": true, "specialKey": 4}),
        ))
        .expect("keys");
        assert_eq!(
            events,
            vec![
                MousepadEvent::Key {
                    text: "hi".to_owned(),
                    modifiers: Modifiers {
                        ctrl: true,
                        ..Modifiers::default()
                    }
                },
                MousepadEvent::Special {
                    index: 4,
                    modifiers: Modifiers {
                        ctrl: true,
                        ..Modifiers::default()
                    }
                }
            ]
        );
    }

    #[test]
    fn ignores_unrelated_packets() {
        let mut other = packet(serde_json::json!({"dx": 1.0, "dy": 1.0}));
        other.kind = "kdeconnect.other".to_owned();
        assert!(parse(&other).is_none());
        assert!(parse(&packet(serde_json::json!({}))).is_none());
    }

    #[test]
    fn parses_presenter_motion() {
        let mut packet = Packet::new(
            PACKET_TYPE_PRESENTER,
            serde_json::json!({"dx": 1.5, "dy": -2.5}),
        );
        assert_eq!(
            parse_presenter(&packet),
            Some(vec![MousepadEvent::Move { dx: 1.5, dy: -2.5 }])
        );
        packet.body = serde_json::json!({"stop": true});
        assert!(parse_presenter(&packet).is_none());
    }

    #[test]
    fn special_key_table_matches_kde() {
        assert_eq!(SPECIAL_KEYS[1], 14);
        assert_eq!(SPECIAL_KEYS[4], 105); // left
        assert_eq!(SPECIAL_KEYS[12], KEY_ENTER);
        assert_eq!(SPECIAL_KEYS[20], KEY_LEFTMETA);
        assert_eq!(SPECIAL_KEYS[32], 88); // F12
    }
}
