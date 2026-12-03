# Changelog

All notable changes to this project are documented here.
Format: [Keep a Changelog](https://keepachangelog.com/en/1.1.0/). Code releases follow SemVer; spec changes use dated labels.

## [Unreleased]

### Planned
- 2026-12-01: CR-18 in progress: plugin switches persist and gate the sidebar/Phone data; the Phone tab overview (battery/connection/notifications from the live adb state), a shared LiveInfo, and Ring above Details in the sidebar (disabled until the KDE Connect link). Verified live (75%→55%→75%, Wi-Fi RSSI, 4G · 3/4, notification count); fmt, clippy -D warnings and 46 tests pass. The sub-pages and the Commands/Remote input/Plugins & Advanced dialogs remain.
- 2026-12-01: Companion (M11) approved from the prototype: real-time indicators, Phone tab, notifications, messages, clipboard manager, telephony, commands, remote input and plugin settings, backed by a KDE Connect link so the GSConnect extension is not required. Implementation starts with live indicators (CR-17), then the Phone tab (CR-18) and the link (CR-19).

### Fixed
- 2026-12-01: the adb RSA key is kept under the app's data directory (`adb-home`) instead of the unwritable sandbox home, so the phone is authorised once and stays authorised after adb server restarts.
- 2026-12-01: after `adb track-devices` restarted, an unchanged device list was not delivered again and the window stayed on “Device discovery failed”; the monitor now resends the first frame.

### Added
- 2026-12-03: CR-19 pairing: Tumbu now answers KDE Connect's LAN handshake itself. `core/kdeconnect` creates a self-signed P-256 certificate named after its device ID, listens on TCP 1716-1764, pins the phone's certificate after pairing, and exchanges `kdeconnect.pair` (timestamp window, verification key). The Link companion page lists paired phones, shows Connected/Offline and protocol version, offers Pair/Unpair, and asks for confirmation with the verification key and certificate fingerprint when the phone starts pairing. No GSConnect dependency. 81 tests pass; live pairing against the phone is still pending.
- 2026-12-03: CR-19 first slice: `core/kdeconnect` reads the KDE Connect protocol (identity packet, protocol 8, device ID/name persistence) and discovers phones on UDP 1716 without GSConnect; the Phone tab gains a **Link companion** page that lists the devices it hears. Pairing is not wired yet, so rows are informational and the page says so. 66 tests pass; live discovery check is pending the phone.
- 2026-12-01: Commands and Remote input dialogs in the hamburger. Commands supports add/delete of named shell commands with persistence (Run disabled until the link exists); Remote input shows the plugin switch and the link state. Plugin switches now verified from the UI: switching Battery off stops its polling and survives a restart. 53 tests pass.
- 2026-12-01: the Phone overview cards open their own pages: Notifications (count from the live state, Clear all disabled with the link reason), Clipboard Manager (disabled sync switch), Messages and Telephony; each page has a back button and explains a disabled plugin on the page itself. Verified with AT-SPI.
- 2026-12-01: plugin switches with a Plugins & Advanced dialog in the hamburger; the nine switches persist to `plugins.conf`, and switching a plugin off stops its adb polling (battery/notifications showed Off while Wi-Fi kept polling). 50 tests pass.
- 2026-12-01: CR-17 real-time sidebar indicators: battery level/charging, notification count, cellular level/network type and Wi-Fi RSSI are refreshed by a lightweight 5 s `live_info` poller while the card is on screen; the Wi-Fi row shows the RSSI in dBm and a strength icon. Build + 46 tests pass; live verified (battery 90→55→90 with a simulated level, Wi-Fi RSSI -49/-47/-48 dBm, notifications 16→17, LTE/4G, Bluetooth Off).
- 2026-12-01: CR-16: Start in the Transfers dialog closes it immediately; the sidebar mockup screen then shows an animated phase (sending files, installing an APK, working, success, failure, finished) and a Show transfers button reopens the queue for details/Retry. Build + 44 tests pass; the live UI check is pending a connected phone.
- 2026-11-30: M7 APK install verified over Wi-Fi too: after `adb tcpip 5555`, the bundled adb installed the app over `192.0.2.7:5555` (`Success`, versionName 0.0.8-beta), complementing the USB install and the Wi-Fi file/folder push.
- 2026-11-30: Per-item **Retry** in the transfer queue (DESIGN's APK section): a failed row gains a Retry button that re-runs only that item, updates the row subtitle and banner live, and removes itself on success. Verified live: a missing source failed, creating it and clicking Retry pushed the file and cleared the button. The terminal output pane is now exposed to assistive technology as a text box named **Output** (readable text verified).
- 2026-11-30: In-app scrcpy/adb updates (CR-14): the Toolchain dialog checks the official GitHub release, downloads the Linux tarball, verifies SHA256SUMS, extracts it into `$XDG_DATA_HOME/.../tools/<version>` and points `current` at it; `Toolchain::locate` prefers it after restart. The Shortcuts dialog now has one close control (the custom button was removed).
- 2026-11-30: M8 adb console: command parser (`install`, `shell`, `push`, ...), streaming output, history with Up/Down, destructive-command confirmation, Stop, and the window-close cleanup; shortcuts reference dialog (scrcpy 5.0 help) in a compact 2–3 column grid; the header menu now has Shortcuts… instead of Add device….
- 2026-11-30: CR-12: the sidebar bottom has **Send files…** and **Install APKs…** buttons that open a GTK file chooser and feed the transfer queue. This gives a reliable path without dragging and does not depend on scrcpy's separate window. Both portal choosers were opened and closed in the live check.
- 2026-11-30: Live drag-and-drop verified on the Tumbu window: a file and a folder were pushed to `/sdcard/Download` over Wi-Fi, with the folder contents intact.
- 2026-11-30: M7 drag-and-drop: whole-window drop target with an OSD hint, a Transfers dialog with a destination (`/sdcard/Download`), APK flags (`-r/-d/-g/-t`), and a sequential queue showing per-item results. APKs install; files/folders are pushed (CR-11).
- 2026-11-30: Wireless debugging TLS transport recognized: `adb mdns services` exposes `_adb-tls-connect` at `192.0.2.42:38481`; Wi-Fi device rows now include their `ip:port` so multiple transports are distinguishable.
- 2026-11-30: M6 saved wireless devices: name + address in a GKeyFile; Save/Connect/Forget in the Add device dialog. No pairing code is stored.
- 2026-11-30: Live wireless verified: switching the USB device created `192.0.2.42:5555`; unplugging USB left the app on that device, the sidebar loaded over TCP, and scrcpy ran with `-s 192.0.2.42:5555`.
- 2026-11-30: M6 Add device dialog: mDNS-discovered pairing/connect services, manual address + pairing code, Connect, and switch a USB device to TCP/IP. The pairing code is only passed to `adb pair` and never shown in the status banner or saved.
- 2026-11-30: M6 wireless core: `core/wireless.rs` parses `adb mdns services` (`_adb-tls-pairing._tcp` / `_adb-tls-connect._tcp`) and wraps `adb pair`, `connect`, `disconnect`, `-s SERIAL tcpip PORT` and the device IP. Commands are argument vectors; the pairing code is never logged or saved. Three unit tests.
- 2026-11-30: M5 presets: named option presets (Save/Load/Delete) stored in a GKeyFile under the app config dir (CR-10; no new dependency). The core round-trip is unit-tested; the Mirror page has a Presets group.
- 2026-11-30: M5 option groups: Audio (source, codec, bit rate, duplicate), Camera (source/id/facing/size/fps/zoom/torch/high-speed, Android 12+), Device control (keyboard/mouse/gamepad modes, keep the screen awake, show touches), Recording (file, format, time limit, record-only), Window (title, on top, fullscreen, borderless) and Advanced (OTG, keep active, screensaver, no power on, window position/size, headless, background, render fit, raw arguments). The option matrix marks these as UI; the rest stay reachable through raw arguments.
- 2026-11-30: M5 first slice: `docs/OPTION-MATRIX.md` covers all 109 long options from the bundled scrcpy 5.0 help, and `scripts/check_option_matrix.py` is the C2 gate (fails on a missing, stale or duplicate row). The Advanced group adds an Additional arguments field, split with shell-like rules and appended last; it is never run through a shell.
- 2026-11-30: CR-4 explicit sizing: `--max-size` now shows the resulting output resolution in pixels (computed from the phone's `wm size`, aspect ratio preserved), and a new Virtual display group takes an explicit width × height for `--new-display=WxH` (Android 12+, a separate display, not the physical screen).
- 2026-11-30: M4 mirror launcher: Mirror page with common scrcpy options (including a borderless-window switch) and Start/Stop, plus a Logs page; `core/options.rs` builds a pure argument vector (unit-tested against the bundled scrcpy 5.0 help) and `core/session.rs` owns one scrcpy child, streams its output and stops it when the window closes.
- 2026-11-30: CR-1 header device menu (`ui/device_switcher.rs`): a flat menu button next to [Sidebar] shows the selected device and opens a popover with the live device list and "Add device"; the sidebar now holds only the phone card.
- 2026-11-30: M3 device sidebar: brand-free phone/tablet mockup, seven collapsible info groups (Device, System, Display, Hardware, Battery, Storage, Network), form-factor detection, Refresh button, and saved sidebar/expanded-group state.
- 2026-11-30: `core/device_info.rs` gathers details with parallel `adb shell` calls and unit-tested parsers; missing fields show "Unavailable".
- 2026-11-30: M2 device discovery: `adb track-devices -l` monitor (length-prefixed frames, restart on server loss), sidebar device list with ready / unauthorized / offline states, S0 empty state with USB-debugging steps, F9 sidebar toggle, per-device placeholder page.
- 2026-11-30: Unit tests for the `track-devices` frame and line parser.
- 2026-11-30: `README.md`: build and install steps, sandbox permission table with reasons, adb port note, development commands, credits and licence.
- 2026-11-29: M1 toolchain: scrcpy 5.0 + adb 37.0.1 provisioned through Flatpak `extra-data` and `apply_extra` (no redistribution); Toolchain dialog (S6) shows versions, paths and the private adb port 5038; core `toolchain.rs` locates the tools without GTK imports.
- 2026-11-29: M0 scaffold: libadwaita window (`AdwApplicationWindow` + `AdwHeaderBar`), GSettings-backed window size, gettext wiring (`src/i18n.rs`, `po/POTFILES.in`), About dialog, Flatpak manifest with offline `cargo-sources.json`, desktop file, metainfo, placeholder icon, GPL-3.0 `LICENSE` and SPDX headers.
- 2026-11-29: "Key features" table F1-F11 in `DESIGN.md`, with the explicit not-in-v1 list.
- 2026-11-29: ASCII wireframes (W1 wide, W2 panel collapsed, W3 narrow) in `DESIGN.md`.
- 2026-11-29: spec pack (`AGENTS.md`, `DESIGN.md`, `CRITERIA.md`, `ARCHITECTURE.md`, `PROGRESS.md`, `CHANGELOG.md`) covering requirements R1-R12, criteria C1-C10, milestones M0-M10 and open decisions D1-D7.

### Fixed
- 2026-11-30: The Shortcuts dialog had both a custom Close button and the window close control; the custom one was removed.
- 2026-11-30: The header "Add device" row did not react to clicks because `AdwActionRow` is not activatable inside a `GtkListBox` by default; it is activatable now, and the main menu has an "Add device…" action as a keyboard path.
- 2026-11-30: Option rows are insensitive while a scrcpy session runs, with the status text saying to stop before changing options; previously a toggle changed nothing because options only apply at Start. The Toolchain dialog now escapes Pango markup in the version subtitles (the scrcpy URL used to trigger a markup warning).
- 2026-11-30: The header device menu closed as soon as it opened. `GtkListBox` emits `row-selected` when the popover maps, and the handler popped the popover down on every selection. It now closes on `row-activated` (single click or Enter), and `update()` emits the selection explicitly once per device-list change.
- 2026-11-30: Every device appeared twice in the sidebar: `set_devices` appended the rows in two loops. Found by visual review of the first M2 build.

### Changed
- 2026-12-01: CR-15: the device popover (with Add device) moved from the header into the sidebar above the mockup; the selected device name is no longer printed under the mockup.
- 2026-12-01: Action labels no longer end with an ellipsis: the header menu shows Shortcuts and Toolchain, and the sidebar buttons show Send files and Install APKs; DESIGN updated to match.
- 2026-11-30: CR-6: the sidebar card now shows battery (icon + %), connection and active-notification indicators; the mockup is larger (132×272 phone, 180×240 tablet) and centred vertically/horizontally. The "Device details" row was removed from the header menu because it did not activate; the sidebar Details button remains.
- 2026-11-30: CR-7: the sidebar also shows a cellular signal-strength icon and the network generation (4G/5G, with 3G/2G fallbacks) from `gsm.network.type` and `dumpsys telephony.registry`.
- 2026-11-30: CR-8: the sidebar shows whether Bluetooth is on or off (`settings get global bluetooth_on`).
- 2026-11-30: CR-9: the sidebar shows whether the Wi-Fi radio is on or off (`settings get global wifi_on`), separate from the USB/Wi-Fi mirroring link.
- 2026-11-30: M7 scope extended by CR-11: non-APK files and folders dropped on the window are pushed to the phone (default `/sdcard/Download`), queued with per-item results, not rejected.
- 2026-11-30: The Advanced group now holds the niche controls (OTG, keep active, disable screensaver, no power on, window position/size, headless, background color, render fit) plus the raw arguments.
- 2026-11-30: CR-5: the seven info groups moved from the sidebar into a "Device details" dialog, opened from the header device menu and a Details button under the mockup; the sidebar keeps only the mockup, name and connection/battery caption.
- 2026-11-30: CR-3: the sidebar opens when a device is detected and closes when the last one leaves (wide windows; a manual toggle wins until the next connection change).
- 2026-11-30: CR-2: the Command preview section is gone from the Mirror page; the exact argv is appended to Logs when a session starts, so the removal does not hide what runs.
- 2026-11-30: The device list and "Add device" moved from the sidebar to the header (CR-1), so the sidebar is a single scrolled card (mockup + info); non-USB devices are labelled Wi-Fi.
- 2026-11-30: Narrow windows (≤ 550 sp) collapse the sidebar into an overlay via an `AdwBreakpoint` setting `AdwOverlaySplitView:collapsed` (the split view does not collapse on its own); the collapsed state is not persisted.
- 2026-11-30: Mockup made smaller (108×224 phone, 156×208 tablet) and its screen tint softened, so the info groups fit next to it.
- 2026-11-30: App ID changed from `io.github.lurima412.Tumbu` to `io.github.Lurima12.Tumbu` to match the GitHub account; desktop file, metainfo, GSettings schema and icon renamed.
- 2026-11-30: D7 revised: adb's standard port 5037 shared with the host server instead of a private 5038, because adb only lets one server own a USB device.
- 2026-11-30: `.cargo/config.toml` is no longer tracked; the Flatpak manifest writes the vendored-source config at build time, so plain `cargo build` works after a clone.
- 2026-11-29: Runtime pinned to `org.gnome.Platform` 50 to match the user's GNOME 50 / Ubuntu 26.04 LTS host (GTK 4.22.5, libadwaita 1.9.4); crate features set to `v4_22` / `v1_9`.
- 2026-11-29: D3 and D7 closed with the user's defaults (extra-data provisioning, private adb port 5038); D5 closed host-matching.
- 2026-11-29: D5 closed: `org.gnome.Platform` 51 (GTK 4.24.1, libadwaita 1.10.0); plan approved and repo created.
- 2026-11-29: phone mockup + detailed info moved from an Overview page into a collapsible right-hand device panel (new R13); `DESIGN.md`, `ARCHITECTURE.md`, `PROGRESS.md`, `CRITERIA.md` updated to match.
- 2026-11-29: mockup is now a static phone/tablet illustration (form-factor detection), not a screenshot; decision D1 closed.
- 2026-11-29: collapsible sidebar moved from the right to the LEFT and merged with the device list (one `AdwOverlaySplitView` sidebar: devices, mockup, info); wireframes W1-W3 redrawn.
- 2026-11-29: project named Tumbu (`io.github.Lurima12.Tumbu`, GPL-3.0); one phone/session at a time; terminal is console-only in v1 (D1, D2, D4 closed); sandbox-permission warning added for options that need `--device=all`.
