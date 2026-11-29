# PROGRESS.md

```
STATE
milestone:   M0 scaffold (done)    updated: 2026-11-29 UTC    by: opencode
done:        intake, decisions, spec pack v3; M0: libadwaita window, GSettings (window size), gettext wiring, Flatpak manifest (GNOME 51) with offline `cargo-sources.json`; build + install + launch verified; fmt/clippy/test pass
in flight:   none
next:        M1 toolchain: provision scrcpy 5.0 + adb via extra-data (D3), show versions, private adb server port (D7)
blocked by:  nothing
```

## Summary
Native GNOME GUI for scrcpy (Rust, GTK4, libadwaita), shipped as Flatpak. Mirroring opens scrcpy's own window; the app adds device list, phone mockup + info, full option UI, wireless pairing, APK drag-and-drop install and an adb terminal.

## Milestones
| ID | Goal | Reqs | Done when |
| --- | --- | --- | --- |
| M0 | Scaffold: libadwaita window, GSettings, i18n wiring, Flatpak manifest that builds and runs | R1, R9, R10 | C5 basics, DoD |
| M1 | Toolchain: locate/provision scrcpy + adb (D3), versions shown, private adb server (D7) | R2, R9 | tools run inside sandbox |
| M2 | USB discovery: `track-devices`, sidebar list, S0 empty state, unauthorized/offline states; baseline measurements | R6, R12 | real phone appears/disappears |
| M3 | Device sidebar section: collapsible left sidebar with static phone/tablet illustration + info groups, form-factor detection, state saved, narrow overlay | R4, R5, R13 | all rows or "Unavailable"; collapse works |
| M4 | Mirror launcher: common options, Start/Stop, Logs, command preview, cleanup | R11 | scrcpy window opens; C7 |
| M5 | Full parity: all option groups, presets, raw args, OPTION-MATRIX script | R2 | C2 passes |
| M6 | Wireless: discovery, pair, connect, switch-to-wireless, saved devices | R7 | C10 wireless |
| M7 | APK drag-and-drop: overlay, queue, progress, results, advanced flags | R8 | C10 USB + wireless |
| M8 | Terminal: command console (no interactive shell), history, destructive-command confirm | R3 | DESIGN S4 ticked |
| M9 | Polish + release: a11y pass, icons, metainfo, About, `LICENSE` + SPDX audit, `.flatpak` bundle, docs | R9, R10 | C1-C10 |
| M10 | (later) Flathub: build from source, lint, submission | R9 | out of v1 |

## File map
| File | Role |
| --- | --- |
| `AGENTS.md` | Entry, rules, precedence |
| `DESIGN.md` | Spec (R1..R13, key features F1-F11, wireframes, screens, states) |
| `CRITERIA.md` | Checks (C1..C10), DoR/DoD |
| `ARCHITECTURE.md` | Environment, layout, Flatpak plan, D1..D7, risks |
| `PROGRESS.md` | State and decisions |
| `CHANGELOG.md` | History |
| `src/` | Rust sources (`main.rs`, `application.rs`, `window.rs`, `config.rs`, `i18n.rs`) |
| `data/` | desktop file, metainfo, GSettings schema, placeholder icon |
| `build-aux/` | Flatpak manifest + `cargo-sources.json` |

## Key decisions
| Date | Decision | Source |
| --- | --- | --- |
| 2026-11-29 | Mirroring = separate scrcpy window; app is launcher + controls | user |
| 2026-11-29 | Distribution: local `.flatpak` / own repo first, Flathub later | user |
| 2026-11-29 | UI English only (i18n-ready strings) | user |
| 2026-11-29 | Stack: Rust + GTK4 + libadwaita; Flatpak; native GNOME look | user (initial brief) |
| 2026-11-29 | Phone mockup + detailed info live in a collapsible sidebar; ASCII wireframes in DESIGN.md | user |
| 2026-11-29 | The sidebar is on the LEFT (one sidebar: device list on top, mockup + info below) | user |
| 2026-11-29 | App name Tumbu; app ID `io.github.lurima412.Tumbu`; licence GPL-3.0 | user |
| 2026-11-29 | An AI agent writes the code | user |
| 2026-11-29 | Sandbox-restricted options: warn + user applies `flatpak override` (no looser default manifest) | user |
| 2026-11-29 | One phone / one mirroring session at a time (R12) | user |
| 2026-11-29 | No interactive `adb shell` for now; console only (D2 closed) | user |
| 2026-11-29 | Mockup is a static illustration (phone or tablet by detected form factor); no screenshot | user |
| 2026-11-29 | Features: full scrcpy parity, adb terminal, phone mockup + info, USB + wireless, APK drag-and-drop | user (initial brief) |
| 2026-11-29 | Plan approved; repo lives in `~/Documents/OpenCode/Profiles/Hobby/tumbu` (spec pack copied there) | user |
| 2026-11-29 | D5 closed: runtime `org.gnome.Platform` 51 (latest installed; GTK 4.24.1, libadwaita 1.10.0) | default |

## Verification log
| Date | Fact | Label | Source |
| --- | --- | --- | --- |
| 2026-11-29 | scrcpy v5.0 released 2026-10-05; hwdec default; adb 37.0.1 bundled; Apache-2.0 | verified | GitHub release page, news coverage |
| 2026-11-29 | v4.0 / v4.1 features listed in DESIGN | verified | news coverage |
| 2026-11-29 | Flatpak: no devices/network by default; `devices=usb` since 1.15.11 | verified | Flatpak docs / man page |
| 2026-11-29 | Linux tarball `scrcpy-linux-x86_64-v5.0.tar.gz` exists | verified | UbuntuHandbook article quoting the release |
| 2026-11-29 | scrcpy's own window installs dropped APKs; `adb pair` needs Android 11+ | approx | prior knowledge, verify in M6/M7 |
| 2026-11-29 | Other scrcpy GUIs exist; none verified as GNOME-native (do not claim novelty) | unverified | search results |
| 2026-11-29 | Tablet detection via `ro.build.characteristics` / 600 dp rule | unverified | check on a real tablet in M3 |
| 2026-11-29 | Platform-tools redistribution terms; runtime contents (SDL3, FFmpeg); whether OTG needs more than `devices=usb`; parsing `/.flatpak-info` for permissions; `ANDROID_ADB_SERVER_PORT` behaviour | unverified | needs check in M0/M1 |
| 2026-11-29 | Dev host: Rust 1.93.1, Flatpak 1.16.6 (>= 1.15.11), flatpak-builder 1.4.8 | verified | `--version` on host |
| 2026-11-29 | GNOME 51 runtime: GTK 4.24.1, libadwaita 1.10.0, GLib 2.90.1; rust-stable extension at `/usr/lib/sdk/rust-stable/bin` | verified | `flatpak run --command=sh org.gnome.Sdk//51` |
| 2026-11-29 | Crates: gtk4 0.11.5, libadwaita 0.9.2, gettext-rs 0.9.0 | verified | crates.io via `cargo search` |
| 2026-11-29 | Tumbu builds in Flatpak offline: `flatpak-builder` 1.4.8 + GNOME 51 SDK + rust-stable, crates from `build-aux/cargo-sources.json` | verified | `/tmp/tumbu-build.log`, exit 0 |
| 2026-11-29 | App launches from the installed Flatpak (`flatpak ps` shows the process, no stderr after 6 s) | verified | manual run on Wayland session |
| 2026-11-29 | `cargo fmt --check`, `cargo clippy --all-targets -- -D warnings`, `cargo test` pass inside the GNOME 51 SDK | verified | run via `flatpak run org.gnome.Sdk//51` |

## Assumptions (confirm at the milestone named)
| ID | Assumption | Confirm at |
| --- | --- | --- |
| A2 | x86_64 only (D6) | M9 |
| A3 | Only `.apk` is accepted on drop; other files rejected | M7 |
| A4 | Form factor = tablet if `ro.build.characteristics` has `tablet`, else smallest width >= 600 dp; unknown -> phone | M3 |
| A6 | One left sidebar holds device list + mockup + info (reading of "sidebar on the left"); alternative: two left columns | M3 |
| A5 | Username spelling in the app ID is exactly `lurima412`; SPDX `GPL-3.0-or-later` (not `-only`); name "Tumbu" has no conflict | M0 / M9 |

## Open questions
D3, D6, D7 in `ARCHITECTURE.md` (all have defaults; D1, D2, D4, D5 closed). Most important before coding: D3 (scrcpy/adb provisioning and platform-tools licence).

## Change requests
None yet.

## Known issues
- Dev-session screenshot capture fails (`gnome-screenshot` cannot reach GNOME Shell and its X11 fallback captures nothing), so the C1 visual review for M0 is still pending. App start itself is verified.

## Build / run / review
M0 commands (verified):
- Build + install: `flatpak-builder --user --install --force-clean --state-dir=/tmp/tumbu-state --repo=/tmp/tumbu-repo /tmp/tumbu-build build-aux/io.github.lurima412.Tumbu.json`
- Run: `flatpak run io.github.lurima412.Tumbu`
- Cargo checks (inside the SDK): `flatpak run --filesystem=$PWD --command=sh org.gnome.Sdk//51` then `export PATH=/usr/lib/sdk/rust-stable/bin:$PATH` and `cargo fmt --check`, `cargo clippy --all-targets -- -D warnings`, `cargo test`.
- Crate sources: `build-aux/cargo-sources.json` is generated from `Cargo.lock` with `flatpak-cargo-generator` (regenerate after dependency changes). Flatpak builds have no network, so the manifest builds with `--offline`.

## Measurements
None yet; baseline after M2.

## Credits
scrcpy by Genymobile / Romain Vimont (Apache-2.0). Android platform-tools by Google (terms unverified). GNOME, GTK, libadwaita, Flatpak projects.
