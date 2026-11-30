# ARCHITECTURE.md — environment, scope, organization

## Environment
| Item | Value | Label |
| --- | --- | --- |
| Language / UI | Rust (stable), GTK4 + libadwaita via gtk4-rs / libadwaita-rs | stated |
| Packaging | Flatpak; `.flatpak` bundle or own repo first | stated + chosen |
| Dev host | Ubuntu, GNOME (from the user's earlier setup) | approx |
| Platform runtime | `org.gnome.Platform` 50 to match the host (GTK 4.22.5, libadwaita 1.9.4); 51 is installed but unused | verified |
| CPU architecture | x86_64 only for v1 | inferred (D6) |
| Licence | GPL-3.0 (SPDX `-or-later` vs `-only`: default `-or-later`, confirm) | stated + inferred |
| Engine | scrcpy v5.0 (2026-10-05, Apache-2.0) + adb from its bundle (platform-tools 37.0.1), provisioned via Flatpak `extra-data` | verified |
| Crates | gtk4, libadwaita, serde/serde_json, async channel crate, `shell-words`-style splitter | pin versions at M0; verify |

## Scope
**In:** everything in DESIGN R1..R13.
**Out (v1):** embedded video, other OSes, split-APK/XAPK, file manager, package manager UI, Flathub submission, telemetry, network use beyond adb.

## Organization (suggested, to confirm)
```
src/
  main.rs  application.rs
  ui/        window.rs sidebar.rs device_card.rs device_switcher.rs drop_overlay.rs
    pages/   mirror.rs terminal.rs logs.rs
    dialogs/ add_device.rs device_details.rs
    widgets/ device_mockup.rs
  core/      (no GTK imports)
    toolchain.rs   locate + version-check scrcpy/adb, set env
    adb.rs     track-devices discovery (M2)
    device_info.rs  getprop/wm/dumpsys parsing for the sidebar (M3)
    options.rs  typed scrcpy options -> argument vector (M4)
    presets.rs  named option presets in a GKeyFile (M5)
    saved_devices.rs  name + address for wireless reconnect (M6)
    session.rs  one scrcpy child, output stream and cleanup (M4)
    wireless.rs  adb mdns/pair/connect/tcpip helpers (M6)
data/   *.desktop  *.metainfo.xml  *.gschema.xml  icons/
build-aux/  io.github.Lurima12.Tumbu.json (Flatpak manifest), cargo-sources.json
po/  docs/  (OPTION-MATRIX.md, notes)
```

## Design notes
- **adb:** invoked as a subprocess with an argument vector. Hotplug via a long-running `adb track-devices` child; reconnect/backoff on exit.
- **scrcpy:** one child process per mirroring session; capture stdout/stderr into Logs; kill on window close/quit (C7).
- **Session (M4):** `core/session.rs` owns the child behind a mutex, pins the device with `-s`, streams stdout/stderr on reader threads into an `async_channel`, and reaps the child in a waiter once both pipes close. `close_request` calls `stop()`, so no scrcpy survives the window. SIGKILL is used for now; graceful state restoration (SIGTERM) is a follow-up.
- **Options model:** a typed `ScrcpyOptions` struct -> `args.rs` builds `Vec<String>`; UI binds to the struct; presets serialize it (JSON); raw args appended last. M5 adds `split_raw_args` (POSIX-like quotes/escapes, no shell) and the C2 gate `scripts/check_option_matrix.py` against `docs/scrcpy-help-5.0.txt`.
- **Rust dependencies:** `build-aux/cargo-sources.json` (generated from `Cargo.lock`) feeds flatpak-builder; the module builds `cargo --offline` because the build sandbox has no network. Regenerate it whenever `Cargo.lock` changes.
- **Threads:** UI on the GLib main loop; subprocess work runs on `gio::spawn_blocking` and returns through `glib::spawn_future_local` (M1 version checks). Long-running adb/scrcpy I/O gets its own channel in M2/M4.
- **Settings:** GSettings for window/state; presets and saved wireless devices in GKeyFiles under the app config dir (CR-10; `serde_json` is not in the offline vendor). Saved devices keep a name and address, never a pairing code.
- **Sidebar:** `AdwOverlaySplitView` (sidebar at start) wrapping the page stack; inside it one column with `device_card.rs` (mockup, name, indicators and Details), vertically centred. The device list lives in the header device menu (`device_switcher.rs`); the seven info groups are in `dialogs/device_details.rs`, opened from the Details button since CR-5. `AdwOverlaySplitView` does **not** collapse on its own, so an `AdwBreakpoint` at ≤ 550 sp sets `collapsed` (and hides the device-name label); the breakpoint is reversible, and `sidebar-visible` is written on close only while the window is wide, so the narrow state is not persisted. Since CR-3 the sidebar opens when a device appears and closes when the last one leaves (wide windows only), while a manual toggle wins until the next connection change. Sidebar open/closed (`sidebar-visible`) and expanded groups (`expanded-groups`) persist in GSettings.
- **Mockup:** `widgets/device_mockup.rs` draws a brand-free phone or tablet from GTK boxes plus a few CSS rules (`device-frame`, `device-screen`); it follows the light/dark theme and is the only custom CSS (C1). Form factor comes from `ro.build.characteristics` or a smallest width of 600 dp.
- **Device info:** `core/device_info.rs` runs `getprop`, `wm size`, `wm density`, `dumpsys battery`, `dumpsys display`, `cmd notification list` (fallback `dumpsys notification`), `dumpsys telephony.registry`, `settings get global bluetooth_on`, `settings get global wifi_on`, `df /data`, `/proc/meminfo` and `ip -4 addr` in parallel on a worker thread; parsing is unit-tested and missing values show "Unavailable". The sidebar uses the battery level/status, notification count, signal level/network generation, Bluetooth state and Wi-Fi radio state for its indicators.
- **Drop:** `GtkDropTarget` for `GdkFileList`; dropped APKs install (`adb install -r`), other files/folders are pushed with `adb push` after `mkdir -p` (CR-11). Sandboxed paths may arrive via the document portal; verify push from a portal path on the real app in M7.
- **Wireless (M6):** discovery uses `adb mdns services` (`_adb-tls-pairing._tcp` and `_adb-tls-connect._tcp`), pairing `adb pair HOST:PORT CODE`, connection `adb connect HOST:PORT`, and USB→TCP switching `adb -s SERIAL tcpip PORT`. Every call is an argument vector; the pairing code is never logged, returned in an error, or saved.
- **Drop:** `GtkDropTarget` for `GdkFileList`; sandboxed paths may arrive via the document portal, so test `adb install` on those paths in M7 (unverified).

## Flatpak plan
**Provisioning (D3, closed):** the official scrcpy Linux tarball (v5.0, 17,883,086 bytes, sha256 `f052ad9e…6549baed`; contains scrcpy, scrcpy-server and adb; verified) is downloaded as Flatpak `extra-data` at install time and unpacked by `apply_extra` into `/app/extra`, so the app does not redistribute it. Source-building scrcpy (SDL3, FFmpeg, libusb, server jar) is the Flathub-friendly path and is postponed.

**Runtime updates (CR-14):** the Toolchain dialog checks the latest official GitHub release, downloads `scrcpy-linux-x86_64-vX.tar.gz`, verifies it against the release `SHA256SUMS.txt`, and extracts it into `$XDG_DATA_HOME/io.github.Lurima12.Tumbu/tools/<version>` with a `current` symlink. `Toolchain::locate` prefers that directory over `/app/extra`; the app restarts to use it. This keeps the Flatpak deployment read-only and needs no extra permissions; the pinned extra-data remains the fallback.

**Proposed `finish-args`** (each needs a written reason, C5):
| Permission | Reason | Label |
| --- | --- | --- |
| `--socket=wayland`, `--socket=fallback-x11`, `--share=ipc` | UI and scrcpy's window | approx |
| `--device=dri` | GPU for scrcpy hardware decoding | verify |
| `--device=usb` (Flatpak >= 1.15.11), else `--device=all` | adb over USB | verified |
| `--share=network` | adb TCP/IP, wireless debugging, mDNS | approx |
| `--socket=pulseaudio` | scrcpy audio playback | approx |
| no `--filesystem=home` | APKs come via drag-drop/portal; add a narrower grant only if M7 proves it necessary | decision |

**Optional, user-enabled permission:** `--device=all` (needed for `--v4l2-sink`; OTG only if `devices=usb` proves insufficient, unverified). The manifest ships without it. The app detects the missing permission (read the `[Context]` section of `/.flatpak-info`, which exists inside the sandbox: verified; exact parsing approx) and shows the DESIGN States warning with `flatpak override --user --device=all io.github.Lurima12.Tumbu` (command form verified). The app never changes permissions.
Hardware decoding via VA-API in Flatpak may need the matching VAAPI extension; scrcpy falls back to software (verified fallback behaviour), so this is not a blocker.

## Risks
| ID | Risk | Mitigation |
| --- | --- | --- |
| K1 | adb server version mismatch between the sandboxed adb and a host adb on port 5037 kills/restarts servers | D7 (revised in M2): share adb's standard port 5037; adb replaces a mismatched host server. Both sides keep their own key, so the phone may ask once per key. Documented in the README |
| K2 | Host udev rules/permissions hide USB devices from the sandbox | Show a clear help state; document steps; test on a clean user |
| K3 | extra-data download fails/changes | pin sha256; show actionable error |
| K4 | New scrcpy options after upgrades break parity | C2 script in CI/pre-release |

## Open decisions
| ID | Decision | Options | Default if the user says "terserah" |
| --- | --- | --- | --- |
| D1 | ~~Mockup screen content~~ | closed: static phone/tablet illustration (user) | - |
| D2 | ~~Terminal engine~~ | closed: line console only; no VTE, no interactive shell in v1 (user) | - |
| D3 | ~~scrcpy + adb provisioning~~ | closed: extra-data tarball v5.0 with pinned sha256; source build before Flathub | - |
| D4 | ~~Name, app ID, licence~~ | closed: Tumbu, `io.github.Lurima12.Tumbu` (GitHub account confirmed), GPL-3.0-or-later (user). Name conflicts still unverified | - |
| D5 | ~~GNOME runtime version~~ | closed: `org.gnome.Platform` 50, host-matching (GTK 4.22.5, libadwaita 1.9.4, verified) | - |
| D6 | Architectures | x86_64 only vs. + aarch64 | x86_64 only |
| D7 | ~~adb server port~~ | closed: adb's standard port 5037, shared with the host. A private port (5038) was tested and rejected: adb only lets one server own a USB device, so the second server never saw the phone (verified) | - |

## Confirmed plan
Approved by the user 2026-11-29. Repo at `~/Documents/OpenCode/Profiles/Hobby/tumbu`. M0 (scaffold) done; milestones live in `PROGRESS.md`.
