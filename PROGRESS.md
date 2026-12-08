# PROGRESS.md

```
STATE
milestone:   v1 feature-complete: M9 and M11 components built; live checks and public release left    updated: 2026-12-08 UTC    by: opencode
done:        M0-M8 verified live; M9: README + metainfo (appstreamcli and desktop-file-validate pass), SPDX audit, `Tumbu.flatpak` bundle, a11y pass (no unnamed interactive control on the pages reachable without a phone), CR-15 verified, CR-16 built (live check pending); M11: CR-17 and CR-18 verified live; CR-19 **live-verified with the phone** (pairing, stable generation-guarded link, Ring, clipboard both ways, notification inbox, SMS conversation list, bulk-request flood fixed, RCS business chats shown with agent identity and image thumbnails, replies gated with a visible reason); CR-20 RunCommand host built, unit-tested, one live tap pending; remote input has a documented RemoteDesktop-portal design and stays disabled; SMS threads now open with centered month headings, and RCS agent ids are shown as readable names; 107 tests, fmt and clippy clean; 69 commits with 0 device/IP identifiers
in flight:   CR-21 file transfers: core share and UI are built and tested; the Wi-Fi route still needs a live check with USB unplugged
next:        with the phone: run an offered command from the phone (RunCommand live), live-check CR-16 transfers; then implement remote input from the DESIGN portal plan and push the public repo
blocked by:  the RunCommand, telephony and CR-16 live checks need the phone; publishing needs a git remote and a stable connection
```

## Summary
Native GNOME GUI for scrcpy (Rust, GTK4, libadwaita), shipped as Flatpak. Mirroring opens scrcpy's own window; the app adds device list, phone mockup + info, full option UI, wireless pairing, APK drag-and-drop install and an adb terminal.

## Milestones
| ID | Goal | Reqs | Done when |
| --- | --- | --- | --- |
| M0 | Scaffold: libadwaita window, GSettings, i18n wiring, Flatpak manifest that builds and runs | R1, R9, R10 | C5 basics, DoD |
| M1 | Toolchain: locate/provision scrcpy + adb (D3), versions shown, adb server (D7) | R2, R9 | tools run inside sandbox |
| M2 | USB discovery: `track-devices`, sidebar list, S0 empty state, unauthorized/offline states; baseline measurements | R6, R12 | real phone appears/disappears |
| M3 | Device sidebar section: collapsible left sidebar with static phone/tablet illustration + info groups, form-factor detection, state saved, narrow overlay | R4, R5, R13 | all rows or "Unavailable"; collapse works |
| M4 | Mirror launcher: common options, Start/Stop, Logs, command preview, cleanup | R11 | scrcpy window opens; C7 |
| M5 | Full parity: all option groups, presets, raw args, OPTION-MATRIX script | R2 | C2 passes |
| M6 | Wireless: discovery, pair, connect, switch-to-wireless, saved devices | R7 | C10 wireless |
| M7 | Drag and drop: APK install plus file/folder transfer, overlay, queue, progress, results, advanced flags | R8, R14 | C10 USB + wireless |
| M8 | Terminal: command console (no interactive shell), history, destructive-command confirm | R3 | DESIGN S4 ticked |
| M9 | Polish + release: a11y pass, icons, metainfo, About, `LICENSE` + SPDX audit, `.flatpak` bundle, docs; plus CR-15 (device popover above the mockup) and CR-16 (auto-close transfers + mockup status animations) | R9, R10 | C1-C10 |
| M10 | (later) Flathub: build from source, lint, submission | R9 | out of v1 |
| M11 | Companion (all-in-one): real-time indicators, Phone tab, notifications, messages, clipboard manager, telephony, commands, remote input, plugins; KDE Connect link so the GSConnect extension is not needed | R15 | companion works without GSConnect |

## File map
| File | Role |
| --- | --- |
| `AGENTS.md` | Entry, rules, precedence |
| `DESIGN.md` | Spec (R1..R13, key features F1-F11, wireframes, screens, states) |
| `CRITERIA.md` | Checks (C1..C10), DoR/DoD |
| `ARCHITECTURE.md` | Environment, layout, Flatpak plan, D1..D7, risks |
| `PROGRESS.md` | State and decisions |
| `CHANGELOG.md` | History |
| `src/` | Rust sources: `main.rs`, `application.rs`, `config.rs`, `i18n.rs`, `core/toolchain.rs`, `ui/` (window, dialogs) |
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
| 2026-11-29 | App name Tumbu; app ID `io.github.Lurima12.Tumbu`; licence GPL-3.0 | user |
| 2026-11-29 | An AI agent writes the code | user |
| 2026-11-29 | Sandbox-restricted options: warn + user applies `flatpak override` (no looser default manifest) | user |
| 2026-11-29 | One phone / one mirroring session at a time (R12) | user |
| 2026-11-29 | No interactive `adb shell` for now; console only (D2 closed) | user |
| 2026-11-29 | Mockup is a static illustration (phone or tablet by detected form factor); no screenshot | user |
| 2026-11-29 | Features: full scrcpy parity, adb terminal, phone mockup + info, USB + wireless, APK drag-and-drop | user (initial brief) |
| 2026-11-29 | Plan approved; repo lives in `~/Documents/OpenCode/Profiles/Hobby/tumbu` (spec pack copied there) | user |
| 2026-11-29 | D5 closed: runtime `org.gnome.Platform` 50 to match the user's GNOME 50 / Ubuntu 26.04 LTS host (GTK 4.22.5, libadwaita 1.9.4) | user (clarification) |
| 2026-11-29 | D3 closed: scrcpy 5.0 Linux tarball via Flatpak `extra-data` (no redistribution); source build stays for Flathub | user (default) |
| 2026-11-29 | D7 revised: adb's standard port 5037, shared with the host server. A private port (5038) cannot see a USB device while the host server owns it (verified) | user |
| 2026-11-29 | D4 confirmed: GitHub username is `Lurima12`, so the app ID is `io.github.Lurima12.Tumbu` | user |
| 2026-11-30 | CR-1: the device list and "Add device" move from the sidebar into a header device menu; the sidebar keeps only the mockup and info card (user chose option A) | user |
| 2026-11-30 | CR-2: the Command preview section is removed from the Mirror page; the exact argv is written to Logs on start instead (user chose removal) | user |
| 2026-11-30 | CR-3: the sidebar opens automatically when a device is detected and closes when the last one leaves; unauthorized/offline counts as a connection, narrow windows keep it as a manual overlay, and a manual toggle wins until the next connection change | user |
| 2026-11-30 | CR-4: the Mirror page shows the explicit output resolution for `--max-size` and offers an explicit W×H virtual display (`--new-display=WxH`, Android 12+); the physical display itself has no W×H option in scrcpy 5.0 (user chose option C) | user |
| 2026-11-30 | CR-5: device info moves from the sidebar into a "Device details" dialog, opened from the device menu and a Details button under the mockup; the sidebar keeps the mockup + name + caption (user chose option 1) | user |
| 2026-11-30 | CR-6: sidebar indicators for battery (icon + %), connection and notifications; mockup larger and centred vertically/horizontally; the header "Device details" row is removed (it did not activate), leaving the sidebar Details button | user |
| 2026-11-30 | CR-7: add a cellular signal-strength icon and the network generation (4G/5G, with 3G/2G fallbacks) to the sidebar indicators | user |
| 2026-11-30 | CR-8: add a Bluetooth indicator showing on/off | user |
| 2026-11-30 | CR-9: add a Wi-Fi radio indicator showing on/off (separate from the USB/Wi-Fi mirroring link) | user |
| 2026-11-30 | CR-10: presets use a GKeyFile/INI store under the app config dir, not JSON; `serde_json` is absent from the offline vendor, so no new dependency (user chose the keyfile option) | user |
| 2026-11-30 | CR-11: M7 also transfers non-APK files and folders by drag and drop (adb push), not only APK installs | user |
| 2026-11-30 | CR-12: "Send files…" and "Install APKs…" shortcuts at the bottom of the sidebar open a file chooser and reuse the transfer queue, because drag and drop cannot target scrcpy's window | user |
| 2026-11-30 | CR-13: a Shortcuts… item in the header menu documents scrcpy keys/gestures from the bundled help; the Add device item is removed from that menu (the device popover and empty-state button remain) | user |
| 2026-11-30 | CR-14: the Toolchain dialog should check for scrcpy/adb updates and update in place; the mechanism is pending because a Flatpak cannot write `/app` or update itself without a new permission/architecture | user |
| 2026-11-30 | CR-15: move the device popover (with Add device) into the sidebar above the mockup, keep it as a popover, and remove the device name under the mockup | user |
| 2026-11-30 | CR-16: Starting a transfer (Send files / Install APKs) closes the dialog and the mockup shows animated phase illustrations (file send, APK install, loading, success/failure, finished) | user |
| 2026-12-03 | CR-20: HP -> laptop commands use KDE Connect's built-in RunCommand plugin (commands offered by the computer, triggered from the phone); laptop -> phone stays adb. Offered commands run as an argv split with `split_raw_args`, never `sh -c` (C3), so pipes/redirection do not work | user |

## Verification log
| Date | Fact | Label | Source |
| --- | --- | --- | --- |
| 2026-12-03 | Android does not answer a UDP announcement: it opens a TCP connection to the announced `tcpPort`, sends its plaintext identity, and expects TLS with reversed roles (the TCP opener is the TLS server). | verified | `LanLinkProvider.kt` + socket probe |
| 2026-12-03 | On this Wi-Fi the limited and subnet broadcasts got no answer; a direct (unicast) identity to the phone's address produced a TCP connection and the phone's identity in under a second. | verified | socket probe + `ss` |
| 2026-12-03 | KDE RunCommand wire format: `kdeconnect_runcommand.json` declares `X-KdeConnect-SupportedPacketType: kdeconnect.runcommand.request` and `X-KdeConnect-OutgoingPacketType: kdeconnect.runcommand, kdeconnect.runcommand.output`; `commandList` is a JSON string of `{key:{name,command}}`; output uses `commandStarted`/`commandOutput`(`stdout`,`stderr`)/`commandFinished`(`success`,`exitCode`) with an `id`. | verified | KDE desktop + Android sources |
| 2026-12-03 | Tumbu identity advertises only enabled plugins; Android's `pluginsForCapabilities` uses the remote's outgoing capabilities against the phone plugin's supported types, so advertising the three RunCommand types is what enables the phone's Run command menu. | verified | `PluginFactory.kt` + `pluginloader.cpp` |
| 2026-12-03 | Commands live over adb on a USB phone (`getprop ro.build.version.release` finished with exit code 0); the no-device path shows "Connect a phone first". | verified | Flatpak build13 + AT-SPI |
| 2026-12-03 | fmt, `clippy --all-targets -- -D warnings` and 97 tests pass; Flatpak builds exit 0 (build16 = CR-20, build17 = unicast/Connect by IP). | verified | cargo + flatpak-builder |
| 2026-12-04 | Known phone addresses are stored in `link.conf` (up to four, newest last) and loaded into discovery on start, so a restart does not need Connect by IP again; local addresses (such as GSConnect on this host) are never remembered. 98 tests pass. | verified | cargo test (unit test for the store) |
| 2026-12-04 | CR-19 pairing succeeded live: Tumbu paired with the phone over the connection the phone opened; the phone's KDE Connect log shows `trusted:true`, a successful TLS handshake (`TLS_ECDHE_ECDSA_WITH_AES_128_GCM_SHA256`), and the certificate is pinned in trusted.conf with protocol 8. | verified | phone logcat + trusted.conf + AT-SPI |
| 2026-12-04 | Correction to the earlier broadcast note: with GSConnect disabled the phone logs "Broadcast identity packet received from Tumbu", so broadcasts do reach it; the earlier "no answer" was contention with GSConnect (the phone rate-limits one UDP packet per IP per second). | verified | phone logcat |
| 2026-12-08 | Messages refresh, live: with the phone answering, "Asking the phone for conversations…" appeared and cleared within ~1.7 s while 149 `kdeconnect.sms.messages` packets arrived; with KDE Connect force-stopped on the phone (silent link), the same action showed "The phone did not answer. Check that KDE Connect is connected on it." after ~10 s. | verified | AT-SPI sampling every 0.25 s + phone logcat |
| 2026-12-08 | A link can report "Connected" while the phone ignores its packets (observed while GSConnect held the phone's companion link: the request went to one link and nothing came back). The 10 s timeout is the honest fallback; there is no general liveness probe yet. | approx | live observation with GSConnect on and off |
| 2026-12-08 | File transfer routes (build44): the transfers dialog offers USB via adb and, without USB, the companion link share plugin over Wi-Fi; APKs install over any ready adb transport and are only delivered to Downloads when no adb exists; folders refuse the share route with a reason. The packet body, payload port and TLS pinning are covered by an end-to-end test with a fake TLS receiver (113 tests). | approx | cargo test; live Wi-Fi send still needs the cable unplugged |
| 2026-12-08 | SMS thread headings and business names, live (build42): the conversation list shows `ABC`, `Acme`, `Sample Bank`, `Sample Life Insurance` and `Sample by Demo Digital` instead of `brand_..._agent@rbm.goog`; the ABC thread and a normal number thread render a centered `November 2026` / `Desember 2026` heading whenever the month changes. The names are derived from the agent id only (domain, `_agent`, and the random token dropped; slugs of three letters or fewer stay uppercase). | verified | AT-SPI label list on the running app |
| 2026-12-08 | Thread loading, live (build43): opening a conversation used to stay on "Loading conversation…" because the phone's answer only repeated messages the list already had and the thread was redrawn only when a batch added something new. Any batch for the open thread now redraws it; the ABC RCS thread shows both month headings and image bubbles, a normal number thread shows its messages and `Send to +1...`, and a silent link falls back to the 10 s message. | verified | AT-SPI after opening each thread; the timeout path shares the code path verified live for the conversation list |
| 2026-12-08 | RCS business chat, live: the phone's SMS plugin forwards RBM conversations as MMS whose address is an agent such as `brand_..._agent@rbm.goog`. The list and thread header now show the agent name (the phone also lists the user's own number on these threads), messages with only an image render the forwarded JPEG thumbnail, and the composer is disabled with "This is an RCS business chat. Reply from the phone's Messages app." A normal number thread keeps Send enabled with "Send to <number>", and a brand sender thread shows "This conversation cannot receive a reply from here." | verified | AT-SPI on the running app + `content query` on the phone |
| 2026-12-08 | Phone page polish, live: the overview is a two-column grid; each notification and conversation is its own card; a long notification folds to three lines with a chevron beside the dismiss cross; the notification Reply control is a 34x34 icon button (accessible name "Reply") shown on hover/focus. The Notifications page no longer repeats the count. | verified | AT-SPI node roles and extents |
| 2026-12-08 | Messages layout, live: the page fills the window (866x677) and the thread area is bounded at 480x583 instead of the whole 6007 px conversation, so the message field and Send stay on screen; the conversation list scrolls inside its own area. | verified | AT-SPI ancestor extents |
| 2026-12-08 | New command page, live: a clamp makes the form rows 445 px wide against the command list's 442 px, instead of stretching against the dialog edges. | verified | AT-SPI list-row extents |
| 2026-12-08 | Resume check after a reboot wiped the `/tmp` vendor and build directories: `cargo vendor` restored them, then `fmt --check`, `clippy --all-targets -D warnings` and 100 tests pass in the GNOME 50 SDK. No source changed since the build31-verified commit (`git diff e3f8655..HEAD` touches DESIGN.md and PROGRESS.md only). | verified | cargo + git |
| 2026-12-04 | a11y audit (M9) of the pages reachable without a phone: every interactive control has a name after labelling the IP, message and reply entries (the terminal entry already had one). | verified | AT-SPI audit script |
| 2026-12-04 | Notifications and SMS are live: the phone's plugin settings were all on for the device, the inbox shows `tumbu_probe` and battery notices, and the Messages page lists the phone's conversations; the app stays near idle CPU after the bulk request once the flood fix is in place (12% / 157 MB during the load). The SMS loading status now clears as soon as messages arrive. | verified | AT-SPI dumps |
| 2026-12-04 | Live link features: Ring rings the phone (it must send `kdeconnect.findmyphone.request`, not `kdeconnect.ping` — `PingPlugin.kt` vs `FindMyPhonePlugin.kt`), clipboard arrives from the phone and "Send clipboard" arrives on it, the phone pushes 16 `kdeconnect.notification` packets in one session, and 325 `kdeconnect.sms.messages` packets arrived with 0 parse failures. | verified | AT-SPI + phone logcat + app stderr |
| 2026-12-04 | Bulk-request flood: because Android swaps the socket on every announcement, Tumbu asked for the SMS conversations again every 10 s; the UI rebuilt hundreds of conversation rows per packet, burned ~9 min CPU in 15 min and the app became unresponsive. Bulk requests are now sent once per real connection (`initialized` set, cleared on Disconnected) and the SMS view rebuilds at most every 400 ms; a desktop notification only fires for a new, unread, recent message. Build26 verifies live. | verified | journal CPU accounting + app stderr |
| 2026-12-04 | Fixed live: Android replaces the TCP link on every announcement; per-device generations now keep the newest sender and skip Disconnected for a replaced link. The Link page sampled "Connected to the phone" 14/15 reads over 30 s (the empty read is an AT-SPI race), and logcat shows only the previous socket closing each cycle. | verified | AT-SPI sampling + phone logcat |
| 2026-12-04 | The trusted link does not stay: right after the handshake the phone logs "LanLink: Socket closed" (~2 ms); the Link page shows "Paired with ... - waiting for the phone"; Tumbu's accept path logged no error, so the closure happens later in Tumbu (or the phone replaces the link each announce). | verified | phone logcat + AT-SPI + app stderr |
| 2026-12-04 | The RunCommand host execution path is covered by unit tests without a phone: start/finish/success/exit code packets and stdout forwarding are asserted by spawning `/bin/true` and `/bin/echo`; 100 tests pass. | verified | cargo test |
| 2026-12-04 | Release tooling: `scripts/build-flatpak.sh` built and bundled the app (`Tumbu.flatpak`, 731 KB; scrcpy/adb still arrive through `extra-data` at install), and `check_option_matrix.py` covers all 109 long scrcpy options. | verified | flatpak-builder + flatpak build-bundle + the gate script |
| 2026-12-04 | Public docs: `appstreamcli validate` and `desktop-file-validate` pass; the README describes the built feature set, the companion link, the sandbox permission list and the commands' limits. | verified | appstreamcli + desktop-file-validate |
| 2026-12-04 | GSConnect runtime detection is not usable inside the sandbox: `NameHasOwner` for `org.gnome.Shell.Extensions.GSConnect` is `false` in the Flatpak but `true` on the host (the session bus is filtered), and GSConnect sends no UDP announcement while its phone is connected. The coexistence hint therefore lives in the Link empty state, with no extra D-Bus permission. | verified | Flatpak gdbus vs host gdbus, 35 s UDP capture |
| 2026-12-03 | Connect by IP: with no phone, entering an address and pressing Connect made Tumbu send the identity unicast to that address (captured on a local UDP socket) on the immediate announce and the next interval; invalid input showed "Enter the phone's IPv4 address...". | verified | Flatpak build17 + AT-SPI + UDP capture |
| 2026-12-03 | Public-release scrub: every commit was rewritten so the phone model, KDE device ID, local IPs and the test APK package no longer appear in file contents or commit messages; a backup bundle was kept outside the repo. | verified | git-filter-repo + grep (0 matches) |
| 2026-12-04 | The scrub was repeated after live-verification notes reintroduced the phone model: all commits and messages are clean again (0 matches, 60 commits) and AGENTS.md now forbids device details in tracked files. | verified | git-filter-repo + grep (0 matches) |
| 2026-11-29 | scrcpy v5.0 released 2026-10-05; hwdec default; adb 37.0.1 bundled; Apache-2.0 | verified | GitHub release page, news coverage |
| 2026-11-29 | v4.0 / v4.1 features listed in DESIGN | verified | news coverage |
| 2026-11-29 | Flatpak: no devices/network by default; `devices=usb` since 1.15.11 | verified | Flatpak docs / man page |
| 2026-11-29 | Linux tarball `scrcpy-linux-x86_64-v5.0.tar.gz` exists | verified | UbuntuHandbook article quoting the release |
| 2026-11-29 | scrcpy's own window installs dropped APKs; `adb pair` needs Android 11+ | approx | prior knowledge, verify in M6/M7 |
| 2026-11-29 | Other scrcpy GUIs exist; none verified as GNOME-native (do not claim novelty) | unverified | search results |
| 2026-11-29 | Tablet detection via `ro.build.characteristics` / 600 dp rule | unverified | check on a real tablet in M3 |
| 2026-11-29 | Platform-tools redistribution terms; runtime contents (SDL3, FFmpeg); whether OTG needs more than `devices=usb`; parsing `/.flatpak-info` for permissions; `ANDROID_ADB_SERVER_PORT` behaviour | unverified | needs check in M0/M1 |
| 2026-11-29 | Dev host: Rust 1.93.1, Flatpak 1.16.6 (>= 1.15.11), flatpak-builder 1.4.8 | verified | `--version` on host |
| 2026-11-29 | GNOME 50 runtime (host match): GTK 4.22.5, libadwaita 1.9.4, GLib 2.88.4; rust-stable extension at `/usr/lib/sdk/rust-stable/bin` | verified | `flatpak run --command=sh org.gnome.Sdk//50` |
| 2026-11-29 | Crates: gtk4 0.11.5, libadwaita 0.9.2, gettext-rs 0.9.0 | verified | crates.io via `cargo search` |
| 2026-11-29 | Tumbu builds in Flatpak offline on GNOME 50: `flatpak-builder` 1.4.8 + GNOME 50 SDK + rust-stable, crates from `build-aux/cargo-sources.json` | verified | `/tmp/tumbu-build50.log`, exit 0 |
| 2026-11-29 | App launches from the installed Flatpak on `org.gnome.Platform/x86_64/50` (`flatpak ps` shows the process, no stderr after 6 s) | verified | manual run on Wayland session |
| 2026-11-29 | `cargo fmt --check`, `cargo clippy --all-targets -- -D warnings`, `cargo test` pass inside the GNOME 50 SDK | verified | run via `flatpak run org.gnome.Sdk//50` |
| 2026-11-29 | scrcpy v5.0 Linux tarball: 17,883,086 bytes, sha256 `f052ad9eb981879e8c5f066c5ef122b39b6c9853b383d6497219030e6549baed`; contains scrcpy, scrcpy-server, adb 37.0.1 | verified | download + `sha256sum` + `tar tzf` |
| 2026-11-29 | scrcpy binary is statically linked for SDL3 3.4.18, FFmpeg 63.1.102 and libusb 1.0.30; only libc/libm/libudev are dynamic; `scrcpy --version` runs in GNOME 50 | verified | `ldd`, sandbox run |
| 2026-11-29 | adb client honours `ANDROID_ADB_SERVER_PORT=5038` (listens on 5038, host 5037 untouched) | verified | `/proc/net/tcp` on host and in sandbox |
| 2026-11-29 | scrcpy passes `ANDROID_ADB_SERVER_PORT` to its adb child and honours `ADB` / `SCRCPY_SERVER_PATH` | verified | fake-adb wrapper log, `scrcpy --help` env section |
| 2026-11-29 | Flatpak `extra-data` + `apply_extra` extracts the tarball into `/app/extra`; scrcpy and adb run inside the app sandbox | verified | `flatpak run --command=sh` checks |
| 2026-11-30 | `adb track-devices -l` frames: 4 hex digits with the payload length, then the payload; `0000` means no devices; each line is `serial<ws>state key:value…` | verified | `timeout 2 adb track-devices -l \| cat -A` |
| 2026-11-30 | A second adb server on a private port cannot see a USB device while the host server owns it; after the host server stops, the device appears as `unauthorized` under the sandbox key | verified | host server stopped/started, `adb devices` |
| 2026-11-30 | adb compares protocol version (both 1.0.41), so the sandbox client 37.0.1 reuses a running host server 34.0.5 on 5037; no second server and no new authorization prompt while that server runs | verified | `ss -ltnp` (server pid is the host adb), `adb version` |
| 2026-11-30 | App with the new ID builds, installs and launches on `org.gnome.Platform/x86_64/50`; `adb track-devices -l` runs as its child | verified | build log exit 0, `flatpak ps`, `pgrep -a -P` |
| 2026-11-30 | `cargo fmt --check`, `cargo clippy --all-targets -- -D warnings` and 5 unit tests (frame parser) pass inside the GNOME 50 SDK | verified | `flatpak run org.gnome.Sdk//50` |
| 2026-11-30 | Physical phone (the test phone, Android 11 / API 30) attached: the sandbox adb sees it as `device` through the shared server on 5037, `adb shell getprop ro.product.model` returns the model, and the app's `track-devices -l` child stays alive with no stderr | verified | `adb devices -l`, `getprop`, `pgrep -a -P` |
| 2026-11-30 | Eight parallel `adb shell` info calls (getprop, wm size, wm density, dumpsys battery, dumpsys display, df /data, /proc/meminfo, ip -4 addr) return in 85 ms on the phone | verified | timed in the app sandbox |
| 2026-11-30 | Android 11 `dumpsys display` has no `mRefreshRate=`; the active mode is `modeId N` and appears as `supportedModes [{id=N, ..., fps=..}]` | verified | phone dump; parser and unit test updated |
| 2026-11-30 | `AdwOverlaySplitView` does not collapse by itself; `collapsed` must be set, typically by an `AdwBreakpoint` (docs example: `max-width: 400sp`). Collapsing hides the sidebar and uncollapsing shows it, so the temporary value must not be persisted | verified | libadwaita 1.9 docs, `python-gi` probe |
| 2026-11-30 | Final M3 + CR-1 build: `flatpak-builder` exit 0; app starts with the header device menu and the sidebar card, `sidebar-visible` restored from settings, Device group expanded, all eight `adb shell` calls fire and stderr is empty | verified | `/tmp/tumbu-build50m.log`, `pgrep` sampling, `gsettings get` |
| 2026-11-30 | M4 build exit 0; Start from the Mirror page spawns scrcpy with `-s <serial>` and the chosen options, Stop removes the process and the status returns to "Not running"; the argv is written to Logs | verified | build log, AT-SPI action, `pgrep -x scrcpy` |
| 2026-11-30 | `--window-borderless` reaches scrcpy: a real session ran as `scrcpy -s <serial> --window-borderless` | verified | `pgrep -af scrcpy` |
| 2026-11-30 | CR-3: restarting with the phone attached leaves "Show Sidebar" pressed (sidebar open); the toggle flips it; the tab switcher (Mirror/Terminal/Logs) works and adds no warnings | verified | AT-SPI state/actions |
| 2026-11-30 | CR-4: with the virtual display switch on, Start produces `scrcpy -s <serial> --new-display=1280x720`; scrcpy refuses it on Android 11 and exits, leaving no process; the new running hint ("stop to change options") is shown | verified | AT-SPI action, `pgrep -ax scrcpy` |
| 2026-11-30 | `scale_to_max` (max-size → output pixels) is unit-tested for native, scaled and no-upscale cases | verified | `cargo test` (16 tests) |
| 2026-11-30 | CR-5: the sidebar shows only the mockup, name, indicators and a Details button (no group rows); Details opens the "Device details" dialog with Device/System/Display/Hardware/Battery/Storage/Network, Refresh reloads, Close dismisses | verified | AT-SPI actions/roles |
| 2026-11-30 | CR-5: the header device-menu "Device details" row did not activate when clicked, so CR-6 removed it; the sidebar Details button is the only entry point | approx | user report + UI tree |
| 2026-11-30 | Sidebar indicators on the phone: battery 78%, USB, cellular 4G, Bluetooth Off, 10 notifications, Details; the info groups appear only in the Device details dialog and the header row is gone | verified | AT-SPI labels |
| 2026-11-30 | 11 parallel info calls (including `dumpsys telephony.registry`, `cmd notification list`, `settings get global bluetooth_on`) return in 156 ms | verified | timed in the sandbox |
| 2026-11-30 | `gsm.network.type=LTE` maps to 4G and `dumpsys telephony.registry` gives the signal level; Bluetooth `settings ...=0` maps to Off | verified | phone output + unit tests |
| 2026-11-30 | CR-9: sidebar shows Wi-Fi On (`settings get global wifi_on=1`) alongside 78%, USB, 4G, Bluetooth Off, 10 notifications and Details | verified | AT-SPI labels |
| 2026-11-30 | C2 gate: `docs/OPTION-MATRIX.md` lists all 109 long options from the pinned scrcpy 5.0 help; `scripts/check_option_matrix.py` exits 0 with "OK: 109 long options covered" | verified | checker run |
| 2026-11-30 | Raw arguments: Advanced → Additional arguments `--max-fps=42 --always-on-top` appears verbatim in the scrcpy argv; an unclosed quote refuses to start and shows "Raw arguments: unclosed ' quote" | verified | AT-SPI EditableText + `pgrep -ax scrcpy` |
| 2026-11-30 | M5 extended groups: 23 unit tests pass, including the full audio/camera/control/recording/window argv order; the Flatpak build exits 0; the widget labels still need a phone check | approx | `cargo test`, build log |
| 2026-11-30 | Presets: GKeyFile round-trip keeps every option (26 tests total) and the Flatpak build exits 0; Save/Load/Delete UI needs a phone check | approx | `cargo test`, build log |
| 2026-11-30 | M6 commands: bundled adb 37.0.1 supports `mdns services`, `pair HOST[:PORT] [CODE]`, `connect HOST[:PORT]` and `tcpip PORT`; the mDNS output parser is unit-tested, but a live pairing service needs a phone with Wireless debugging | approx | `adb` usage output, 29 unit tests |
| 2026-11-30 | M6 Add device dialog: `app.add-device` opens it; Discovered shows the mDNS empty state, manual IP + pairing code with Pair/Connect, and the USB switch group; the code is only in its field | verified | D-Bus action + AT-SPI |
| 2026-11-30 | Advanced group now holds OTG, keep active, screensaver, no power on, window X/Y/width/height, headless, background, render fit and raw arguments; preset "Daily Driver" is listed with Load/Delete/Save | approx | AT-SPI labels; live Load/Delete pending |
| 2026-11-30 | Live wireless: Switch USB→wireless created `192.0.2.42:5555`; after unplugging USB the app auto-selected it, the sidebar loaded over TCP (`83%`, `Wi-Fi`, `4G`, Bluetooth Off, 20 notifications) and scrcpy started with `-s 192.0.2.42:5555`; Stop left no process | verified | `adb devices -l`, AT-SPI, `pgrep -ax scrcpy` |
| 2026-11-30 | Add device row: it is `activatable` now and the user confirmed the click opens the dialog; the `app.add-device` menu action also works | verified | user confirmation + D-Bus action |
| 2026-11-30 | Saved devices: Save created "Example Phone Wi-Fi" → `192.0.2.42:5555`, Connect worked and Forget removed the row; no pairing code is stored | verified | AT-SPI actions + config file |
| 2026-11-30 | Wireless debugging: `adb mdns services` reported `_adb-tls-connect` at `192.0.2.42:38481`; `adb devices` lists both 38481 (TLS) and 5555 (tcpip) as `device`. No pairing service was needed because the phone already trusts the adb key | verified | `adb mdns services`, `adb devices -l` |
| 2026-11-30 | The pairing-code flow is implemented (manual + discovered Use→Pair), but not exercised live: the phone auto-connected with the existing key. Wi-Fi device rows now show their `ip:port` so the two transports are distinguishable | approx | code + UI; unpairing would be destructive |
| 2026-11-30 | M6 wireless complete: USB→TCP, unplug, TCP sidebar/mirror, saved devices, Wireless-debugging TLS transport | verified | logs above |
| 2026-11-30 | Live DnD on the Tumbu window: `/sdcard/Download/tumbu-drop-test.txt` and `tumbu-drop-folder/hello.txt` arrived intact over Wi-Fi | verified | `adb shell ls/cat` |
| 2026-11-30 | CR-12: the sidebar's Send files… and Install APKs… buttons open the portal chooser titled "Send files" / "Install APKs" and close cleanly; actual selection feeds the verified transfer queue | verified | AT-SPI + Nautilus chooser |
| 2026-11-30 | M8 terminal: `shell touch /sdcard/Download/tumbu-terminal-test` typed in the console created the file on the phone; the tab shows the console, Clear/Stop/Run | verified | AT-SPI + `adb shell ls` |
| 2026-11-30 | M8 menu/shortcuts: app actions are `toolchain`, `shortcuts`, `about` (Add device removed); the Shortcuts dialog opens with Device navigation/Gestures/Window/Clipboard/Camera/Files in a 2–3 column grid | verified | D-Bus action + AT-SPI |
| 2026-11-30 | CR-14: Check offered scrcpy 5.0.1; Update downloaded/verified/extracted to `tools/current`; after restart the dialog shows 5.0.1 and adb 1.0.41 from that path; a second check says up to date | verified | Toolchain dialog + `--version` |
| 2026-11-30 | Shortcuts dialog now has a single close control; the duplicate custom Close button was removed | verified | AT-SPI button count |
| 2026-11-30 | APK install live over USB: the sidebar/drag queue installed `com.example.app` (32 MB) and `Finished` was shown; `dumpsys package` lists `.MainActivity` | verified | Transfers dialog + `pm`/`dumpsys` |
| 2026-11-30 | Per-item Retry: a missing source failed (`cannot stat ... No such file or directory`) and the row gained a Retry button; creating the file and clicking Retry pushed it to `/sdcard/Download` and the button disappeared | verified | Transfers dialog + AT-SPI + `adb shell ls` |
| 2026-11-30 | APK install over Wi-Fi (TCP): after `adb tcpip 5555`, `adb -s 192.0.2.7:5555 install -r com.example.app...` returned `Success`; `pm list packages` then listed `com.example.app` (versionName 0.0.8-beta) | verified | bundled adb + `pm`/`dumpsys` |
| 2026-12-01 | CR-15: the device switcher (`No device`) sits inside the sidebar (tree depth 13) while header controls are at depth 16; the card shows only the "No device selected" placeholder (no name under the mockup); clicking the switcher opens the popover with "No devices found" and "Add device" | verified | AT-SPI tree |
| 2026-12-01 | CR-16: `cargo fmt`, `clippy --all-targets -- -D warnings` and 44 tests pass (two new mockup-status tests); the Flatpak build compiles and installs, and the binary contains the new labels. The live flow (Start closes the queue, mockup phases, Show transfers) is pending a connected phone | approx | cargo + flatpak build |
| 2026-12-01 | Companion prototype reviewed and approved; the prototype had one bug: a Notifications card with the plugin off opened Plugins & Advanced instead of Notifications. The real project must not copy it: feature entries always open their own view | verified | user approval + prototype |
| 2026-12-01 | CR-17 live: the sidebar showed 90%, -49 dBm, 4G, Off and 17 notifications matching adb; `dumpsys battery set level 55` moved the label to 55% and `reset` returned it to 90%; RSSI changed -49/-47/-48 and the notification count moved 16→17 | verified | AT-SPI + adb |
| 2026-12-01 | CR-18 first slice live: the Phone tab shows USB · adb, 75% Charging, -48 dBm, 4G · 3/4 and 15 notifications; `dumpsys battery set level 55` moved the card to 55% and `reset` returned it to 75/76%. Clipboard/Messages/Calls state that they need the companion link; Ring is above Details and disabled | verified | AT-SPI + adb |
| 2026-12-01 | adb key fix: inside Flatpak `$HOME/.android` is not writable, so every adb server start generated a new key and the phone asked to authorise it again. `Toolchain::configure` now points `HOME` at `$XDG_DATA_HOME/<app>/adb-home`; the key persists and the app sees the phone as `device` after server restarts | verified | /proc environ + adb devices |
| 2026-12-01 | Discovery recovery: after `adb track-devices` restarted with the same device list the list was suppressed, leaving the window on “Device discovery failed”. The monitor now clears the last frame on restart, so the first frame is always delivered | verified | live kill-server + AT-SPI |
| 2026-12-01 | CR-18 sub-pages: each overview card is a button that opens its own page (Notifications 17 + Clear all disabled, Clipboard Manager with a disabled Sync switch, Messages, Telephony), and the back button returns to the overview. With notifications off, the card still opens the page, which shows "Notifications: plugin is off.", Off and an insensitive body | verified | AT-SPI |
| 2026-12-01 | Commands dialog: opens from the hamburger, shows an empty state, the + button switches to an in-dialog form, `SetTextContents` filled Name/Command, Add enabled and the row appeared with Run disabled ("Companion link required"); the entry persisted in `commands.conf` after a restart and Delete removed it (count=0, empty state back). The form is a stack page because a nested AdwDialog replaces its parent dialog | verified | AT-SPI + config file |
| 2026-12-01 | Plugin switches from the UI: after focusing the window (org.gtk.Application.Activate) the dialog content is exposed; toggling Battery off wrote `battery=false` immediately, the sidebar showed Off within a poll, and after a restart the dialog switch was off and both the sidebar and the Phone card showed Off. Opening the dialog alone does not write the file | verified | AT-SPI + config file |
| 2026-12-01 | Plugin switches: `Plugins & Advanced` is in the hamburger; the dialog shows nine switches and loads a saved file (battery/notifications off, remote input off by default, others on). With battery and notifications off, the sidebar and Phone tab show Off and a 12 s process sample saw 0 `dumpsys battery`/notification calls while `dumpsys wifi` still ran 25 times. Direct switch clicks could not be injected in this Wayland session; the save/load path was exercised through the file | verified | AT-SPI + config file + process sample |
| 2026-11-30 | Terminal output accessibility: the read-only output pane is an AT-SPI `text box` named "Output" whose text ("$ shell echo tumbu-a11y-output / tumbu-a11y-output / [exit 0]") is readable | verified | AT-SPI `Text.GetText` |

## Assumptions (confirm at the milestone named)
| ID | Assumption | Confirm at |
| --- | --- | --- |
| A2 | x86_64 only (D6) | M9 |
| A3 | APKs install; any other file or folder is pushed to `/sdcard/Download` (CR-11) | done |
| A4 | Form factor = tablet if `ro.build.characteristics` has `tablet`, else smallest width >= 600 dp; unknown -> phone | M3 |
| A6 | One left sidebar holds the mockup + info card; the device list lives in the header menu (CR-1) | done |
| A5 | Username spelling in the app ID is exactly `Lurima12`; SPDX `GPL-3.0-or-later` (not `-only`); name "Tumbu" has no conflict | M0 / M9 |

## Open questions
D6 in `ARCHITECTURE.md` (default: x86_64 only). D1-D5 and D7 are closed. The platform-tools redistribution terms stay `unverified`, but extra-data means Tumbu does not redistribute them.

## Change requests
| ID | Request | Cost | Status |
| --- | --- | --- | --- |
| CR-1 | Move the device list + "Add device" out of the sidebar into a header device menu, so the sidebar is only the phone card (user chose option A) | `ui/device_switcher.rs` (new), `ui/devices.rs`, `ui/sidebar.rs`, `ui/window.rs`, `ui/mod.rs`, DESIGN W1-W3/S2; no milestone shift | accepted, built |
| CR-2 | Remove the Command preview section from the Mirror page; keep writing the exact argv to Logs on start (user chose removal over a Copy button) | `ui/pages/mirror.rs`, `core/options.rs` preview stays for Logs, DESIGN S3/W1, CHANGELOG; no milestone shift | accepted, verified |
| CR-3 | Sidebar opens on device connect and closes when no device is left; unauthorized/offline counts, narrow windows stay manual, manual toggle wins until the next change | `ui/window.rs`, DESIGN W1/navigation, ARCHITECTURE sidebar note, CHANGELOG; no milestone shift | accepted, verified |
| CR-4 | Explicit size: show the computed output resolution for `--max-size` and add a W×H virtual display using `--new-display` (Android 12+); no fake W×H flag for the physical display | `core/options.rs`, `ui/pages/mirror.rs`, `ui/device_card.rs`, `ui/sidebar.rs`, `ui/window.rs`, DESIGN S3, CHANGELOG; part of M5 | accepted, verified (argv + unit test; the output label itself is visual) |
| CR-5 | Move the seven info groups into a "Device details" dialog; entry points: a row in the header device menu and a Details button under the mockup; sidebar keeps mockup + name + caption | `ui/dialogs/device_details.rs` (new), `ui/device_card.rs`, `ui/device_switcher.rs`, `ui/sidebar.rs`, `ui/window.rs`, `ui/dialogs/mod.rs`, `po/POTFILES.in`, DESIGN S2, CHANGELOG; no milestone shift | accepted, verified (Details → dialog, Refresh, Close; the header entry was removed in CR-6) |
| CR-6 | Battery/connection/notification indicators, larger centred mockup, remove the non-working header Device details row | `ui/device_card.rs`, `ui/sidebar.rs`, `ui/widgets/device_mockup.rs`, `ui/device_switcher.rs`, `ui/window.rs`, `core/device_info.rs`, DESIGN S2/W1, ARCHITECTURE, CHANGELOG; no milestone shift | accepted, verified (labels + code; mockup size/centring is visual) |
| CR-7 | Cellular signal icon + network generation (4G/5G, 3G/2G fallback) | `core/device_info.rs`, `ui/device_card.rs`, DESIGN S2/W1, CHANGELOG; no milestone shift | accepted, verified (4G on the phone; parser unit-tested) |
| CR-8 | Bluetooth on/off indicator | `core/device_info.rs`, `ui/device_card.rs`, DESIGN S2/W1, CHANGELOG; no milestone shift | accepted, verified (Off on the phone) |
| CR-9 | Wi-Fi on/off indicator (radio state, separate from the USB/Wi-Fi link) | `core/device_info.rs`, `ui/device_card.rs`, DESIGN S2/W1, CHANGELOG; no milestone shift | accepted, verified (On on the phone) |
| CR-10 | Presets in a GKeyFile instead of JSON (no offline `serde_json`); Save/Load/Delete on the Mirror page | `core/presets.rs` (new), `ui/pages/mirror.rs`, Cargo.toml (direct glib), DESIGN S3, ARCHITECTURE, CHANGELOG; part of M5 | accepted, partially verified (Daily Driver listed/saved; Load/Delete pending) |
| CR-11 | Drag-and-drop file/folder transfer to the phone in M7, alongside APK installs | `core/transfer.rs` (new), drop overlay + queue UI, DESIGN R14/F12/drag-drop, CHANGELOG; part of M7 | accepted, verified (live file + folder push) |
| CR-12 | Send files… / Install APKs… shortcuts at the bottom of the sidebar; file chooser feeds the same transfer queue; no menu items | `ui/sidebar.rs`, `ui/window.rs`, DESIGN S2/W1, CHANGELOG; part of M7 | accepted, verified (both portal choosers open and close; the queue is verified by DnD) |
| CR-13 | Shortcuts… menu item + reference dialog; remove Add device from the header hamburger | `ui/dialogs/shortcuts.rs` (new), `ui/window.rs`, `ui/dialogs/mod.rs`, `po/POTFILES.in`, DESIGN S7, CHANGELOG; part of M8 | accepted, verified (dialog opens via app.shortcuts; 2–3 column grid) |
| CR-14 | Check/update scrcpy + adb from the Toolchain dialog | runtime download: official GitHub tarball → verify SHA256SUMS → extract into app data → `tools/current`; `updates.rs`, `toolchain.rs`, `ui/dialogs/toolchain.rs`, DESIGN S6, ARCHITECTURE D3, CHANGELOG | accepted, verified (5.0.1 installed; restart uses it; second check up to date) |

| CR-15 | Move the device popover (with Add device) into the sidebar above the mockup; keep it a popover; remove the device name under the mockup | `ui/device_switcher.rs`, `ui/sidebar.rs`, `ui/device_card.rs`, `ui/window.rs`, DESIGN navigation/S2/W1-W3, CHANGELOG; part of M9 | accepted, verified (switcher in the sidebar above the mockup; popover opens with Add device/No devices found; name label removed; live device-row check pending a phone) |
| CR-16 | Start in the Transfers dialog closes it immediately and the sidebar mockup shows animated status illustrations (send files, install APK, working/loading, success or failure, finished); a status control reopens the queue | `ui/dialogs/transfers.rs`, mockup widget/`ui/device_card.rs`, `ui/sidebar.rs`, `ui/window.rs`, DESIGN S2/drag-drop, ARCHITECTURE if needed, CHANGELOG; part of M9 | accepted; implementation + build + 44 tests pass; live UI check pending a connected phone |
| CR-17 | Real-time sidebar indicators: battery level/charging, Wi-Fi RSSI, cellular level/dBm, notification count, refreshed by adb polling while a device is ready; pause when unfocused | `core/live_info.rs` (new), `ui/device_card.rs`, `ui/sidebar.rs`, parsers + tests, DESIGN S2, CHANGELOG; part of M11 | verified live (battery 90→55→90; Wi-Fi RSSI -49/-47/-48 dBm; notifications 16→17; LTE 4G; Bluetooth Off) |
| CR-18 | Companion UI from the approved prototype: Phone tab (overview cards), Notifications, Messages, Clipboard Manager, Telephony, Commands, Remote input, Plugins & Advanced dialogs, Ring in the sidebar, hamburger entries; plugin off stops the feature | `ui/pages/phone.rs` + dialogs (new), `ui/window.rs`, `ui/sidebar.rs`, `ui/device_card.rs`, DESIGN S2/S8-S16/W1-W3, CHANGELOG; part of M11 | done and verified live: overview + four sub-pages, persisted plugin switches that stop polling, Commands add/delete, Remote input dialog; Ring stays disabled until CR-19 |
| CR-19 | KDE Connect companion link: mDNS discovery, TLS pairing, capability negotiation, plugin packets (battery, connectivity, notifications, clipboard, telephony, commands, ping, SMS, remote input); GSConnect not required | `core/kdeconnect/` (new), `ui/pages/phone.rs` link page, Flatpak network permission, DESIGN (Companion link), ARCHITECTURE D8, CHANGELOG; part of M11 | in progress: UDP + TCP discovery verified and the phone appears live; TLS pairing (P-256 certificate, pinned certs, verification key, pair either way) implemented; notifications/clipboard/telephony/SMS implemented; live pairing + feature check pending the user accepting on the phone; broadcast-blocked networks need Connect by IP (built, not yet tested) |
| CR-20 | Phone -> laptop commands through KDE Connect's RunCommand plugin: advertise `kdeconnect.runcommand.request`/`.runcommand`/`.runcommand.output`, keep a second list offered to the phone, run it here as argv (never `sh -c`), stream output back, open the Commands dialog on `setup`, stop on `stop` | `core/kdeconnect/runcommand.rs` (new), `core/commands.rs`, `core/kdeconnect/link.rs`/`plugins.rs`, `ui/dialogs/commands.rs`, `ui/window.rs`, DESIGN Dialogs, CHANGELOG; part of M11 | implemented and built (Flatpak exit 0); 97 tests pass; live check pending pairing |

## Known issues

- 2026-12-01: CR-17 polls `dumpsys wifi` for RSSI every 5 s; the dump can be large on some Android versions. Measure it on the test phone and consider a slower RSSI cadence (or `cmd wifi status` on Android 12+) if it is heavy.
- 2026-11-30: the runtime scrcpy update lives in the app data dir (`tools/current`) and takes precedence over the Flatpak extra-data. There is no UI yet to remove it and return to the bundled tools; manual cleanup is deleting that directory.
- 2026-11-30: drag and drop works only on Tumbu's own window. scrcpy's separate window is not ours to instrument: scrcpy handles its own drops (APK installs), and in the Flatpak a dropped file may arrive as a document-portal path that scrcpy cannot open. A "Send files…" picker in Tumbu is the proposed fallback.
- 2026-11-30: before publishing, the git history still contains the real test-phone model (20 matches) and LAN IP (33 matches). Scrub it with `git filter-repo`/re-init before pushing; the current tree uses placeholders.
- 2026-11-30: the pairing-code flow was not exercised live because the phone was already paired with the adb key and Wireless debugging auto-connected. The code path is implemented and the code is never logged/saved; unpairing the phone would be required to force the pairing dialog.
- 2026-11-30: opening the main menu logs `Gdk-WARNING: Tried to map a grabbing popup with a non-top most parent` (twice). The menu actions are `app.toolchain`, `app.shortcuts` and `app.about` now; watch whether the popup warning affects the visible menu.
- 2026-11-30: sidebar indicators are a snapshot from the last device selection. The Device details dialog's Refresh updates the dialog and the shared info, but not the card labels; a periodic or explicit card refresh is a follow-up.
- 2026-11-30: one transient GTK warning at startup: `gtk_widget_size_allocate(): attempt to allocate AdwBin widget ... with width -2147482782 and height 592`. It appears once, does not repeat on tab switches or sidebar toggles, and the UI is correct. Watch for recurrence; if it becomes reproducible, bisect the ViewStack/PreferencesPage initial layout.
- Dev-session screenshot capture still fails in the agent session; the user supplies screenshots instead. 2026-11-30: the wide layout was reviewed (model, caption, Battery, all seven groups) and the user said continue. The narrow overlay (`collapsed` at ≤550 sp) is verified at the libadwaita level but its final look (overlay from the left, icon-only device button) and the dark theme still need a visual pass; neither blocks M4.
- M2 device verification is partial: with the phone attached, the sandbox adb (shared server on 5037) lists it as `device` and `adb shell getprop` works, and the app's `track-devices -l` child stays alive with no stderr. The row rendering itself could not be inspected visually (no screenshot path), so C1 and the unauthorized/offline rows stay unverified.
- `appstreamcli validate` reports one warning (`url-homepage-missing`) and two infos (description first word, missing developer info). Fill the homepage and developer at M9, when the repository URL and author name are final.

## Build / run / review
M0-M2 commands (verified):
- Build + install: `flatpak-builder --user --install --force-clean --state-dir=/tmp/tumbu-state50 --repo=/tmp/tumbu-repo50 /tmp/tumbu-build50 build-aux/io.github.Lurima12.Tumbu.json` (the scrcpy `extra-data` tarball is downloaded at install time, so this step needs network)
- Run: `flatpak run io.github.Lurima12.Tumbu`
- Toolchain check: menu → Toolchain…, or `flatpak run --command=sh io.github.Lurima12.Tumbu -c '/app/extra/scrcpy --version; /app/extra/adb version'`
- Device discovery check: `flatpak run --command=sh io.github.Lurima12.Tumbu -c '/app/extra/adb devices -l'` (talks to the server on 5037)
- Cargo checks (inside the SDK): `flatpak run --filesystem=$PWD --filesystem=/tmp/tumbu-vendor --command=sh org.gnome.Sdk//50` with `cargo/vendor` symlinked to `/tmp/tumbu-vendor`, then `export PATH=/usr/lib/sdk/rust-stable/bin:$PATH` and `cargo fmt --check`, `cargo clippy --all-targets -- -D warnings`, `cargo test`. A plain `cargo build` on the host needs no vendoring: `.cargo/` is not tracked.
- Crate sources: `build-aux/cargo-sources.json` is generated from `Cargo.lock` with `flatpak-cargo-generator` (regenerate after dependency changes). Flatpak builds have no network, so the manifest builds with `--offline`.

## Measurements
Baseline taken 2026-11-30 on the dev host (GNOME 50, Wayland), Flatpak build, empty device list. Method: `flatpak run` + poll `NameHasOwner` on the session bus; `/proc/<pid>/stat` over 10 s; `VmRSS` after 6 s idle.

| What | Value | Notes |
| --- | --- | --- |
| Cold start to D-Bus name owned | 695 ms | window paint not measured (screenshot capture unavailable) |
| Idle CPU (empty state, 10 s sample) | < 0.01 % | below one tick per 10 s |
| Idle memory (RSS, empty state) | 136.7 MB | includes GTK4, libadwaita and Mesa |
| Threads at idle | 13 | one is the `track-devices` reader |
| Device sidebar refresh time | 121 ms | 12 parallel `adb shell` calls on the the test phone (Android 11): getprop, wm size/density, dumpsys battery/display/telephony.registry, cmd notification list, df, meminfo, ip, settings bluetooth_on and wifi_on; phone over USB |

## Credits
scrcpy by Genymobile / Romain Vimont (Apache-2.0). Android platform-tools by Google (terms unverified). GNOME, GTK, libadwaita, Flatpak projects.
