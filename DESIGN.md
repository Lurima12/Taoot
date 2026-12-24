# DESIGN.md — Taoot: what the user receives

## Goals and principles
- **P1 Native first:** libadwaita widgets, GNOME HIG, follow system light/dark and accent. No custom theme.
- **P2 scrcpy stays the engine:** the app builds CLI arguments and launches scrcpy; it never re-implements mirroring.
- **P3 Parity over simplification:** every scrcpy option is reachable; friendly controls for common ones, raw args for the rest.
- **P4 Phone at hand:** mockup + details live in the collapsible left sidebar next to every page; one click hides it.
- **P5 No hidden commands:** the exact command is always visible ("Show command") and copyable.
- **P6 Fail visibly:** every adb/scrcpy failure shows a human cause plus raw stderr.

## Requirements
| ID | Requirement | Source: stated / chosen / inferred (needs confirming) |
| --- | --- | --- |
| R1 | GUI for scrcpy in Rust + GTK4 + libadwaita, GNOME-native look | stated |
| R2 | All scrcpy features available (every option reachable, raw-args fallback) | stated |
| R3 | Built-in terminal for adb commands | stated |
| R4 | Android device mockup (static illustration, phone or tablet) inside a collapsible left sidebar | stated |
| R5 | Detailed phone information in that same sidebar | stated |
| R6 | Connect over USB cable | stated |
| R7 | Connect wirelessly (pair, connect, switch USB -> Wi-Fi) | stated |
| R8 | Sideload APK by drag and drop (flagship) | stated |
| R9 | Flatpak; local bundle plus Taoot's own signed repository and GitHub releases (Flathub dropped by CR-41) | stated + chosen |
| R10 | UI text English only; strings i18n-ready | chosen |
| R11 | Mirror = separate scrcpy window; app is launcher + controls | chosen |
| R12 | Several devices listed; one selected; one phone and one mirroring session at a time | stated |
| R13 | Sidebar and each info group collapsible; state remembered | stated |
| R14 | Transfer files and folders to the phone by drag and drop (not only APK installs) | stated (CR-11) |
| R15 | All-in-one companion without the GSConnect extension: real-time battery/signal/notifications, notifications, messages, clipboard manager, telephony, commands, remote input via a KDE Connect link | stated + approved prototype |

## Key features (must exist in v1)
| ID | Feature | Reqs | Milestone |
| --- | --- | --- | --- |
| F1 | Device list: live USB add/remove, states ready/unauthorized/offline, several devices | R6, R12 | M2 |
| F2 | Guided setup: empty state, USB-debugging steps, missing adb/scrcpy and sandbox-permission warnings | R6, R9 | M1-M2 |
| F3 | Wireless: pair by code, connect, switch USB -> Wi-Fi, auto-discover (mDNS), reconnect saved devices | R7 | M6 |
| F4 | Mirror launcher: Start/Stop, scrcpy's own window, session log, no orphan processes | R11 | M4 |
| F5 | Full scrcpy options UI + presets + raw args + command preview | R2 | M5 |
| F6 | Device sidebar: static phone/tablet illustration + detailed info, collapsible, state remembered | R4, R5, R13 | M3 |
| F7 | APK drag-and-drop install: queue, progress, readable errors, optional flags | R8 | M7 |
| F8 | ADB terminal: command console, history, destructive-command confirm (no interactive shell in v1) | R3 | M8 |
| F9 | Logs: per-session scrcpy/adb output, copy, clear | R2 | M4 |
| F10 | Native GNOME UX: adaptive layout, light/dark, shortcuts (Ctrl+N, Ctrl+Return, F9), toasts, About | R1 | M0, M9 |
| F11 | Flatpak: scrcpy + adb provisioned, least-privilege sandbox, `.flatpak` bundle | R9 | M0-M1, M9 |
| F12 | Drag and drop: APK install plus file/folder push to the phone, queued with results | R8, R14 | M7 |
| F13 | Phone tab: live overview cards + Notifications, Messages, Clipboard Manager, Telephony pages | R15 | M11 |
| F14 | Companion link: KDE Connect discovery/pairing/plugins; Ring in the content header; Commands, Remote input and Plugins & Advanced dialogs | R15 | M11 |
| F15 | Start at Login: menu toggle through the desktop Background portal; hidden startup keeps the companion link alive without opening a window | R1 | M11 |

Not in v1 (each needs a yes = CR): interactive `adb shell`, several simultaneous mirroring sessions, embedded video, split APK/XAPK, quick-toggle bar, screenshots, Windows/macOS, rooting, file/package manager, Flathub submission (dropped by CR-41), telemetry.

## Window and navigation
`AdwApplicationWindow` with an `AdwOverlaySplitView` (sidebar at start; chosen over `AdwNavigationSplitView` because the user must be able to hide it) (R4, R12, R13):
- **Two pane headers (CR-30, CR-44):** each pane owns its `AdwToolbarView`/`AdwHeaderBar`, level with the other. The sidebar header holds [Remote input] at the start, the centered device switcher and [Commands] at the end. The content header holds [Ring], the [Sidebar] toggle and the single suggested [Mirroring]/[Stop] button at the start (Ring is left of the sidebar toggle and outside the sidebar), the view tabs in wide mode and [Menu] at the end. The sidebar header shows no window title buttons; the content header keeps them.
- **Three responsive modes (CR-42):** two `AdwBreakpoint`s cut the window into wide, medium and narrow layouts. In **wide** (> 900 sp) the sidebar docks, the native `AdwViewSwitcher` sits centered in the content header with icon and label side by side, and the Phone overview has two columns. In **medium** (721-900 sp) the sidebar still docks, the tabs move to an `AdwViewSwitcherBar` at the bottom of the content pane with icon above label (the header's title widget is cleared), and the Phone overview becomes one column. In **narrow** (≤ 720 sp) the bottom tabs stay and the sidebar collapses into an overlay; below the 400x540 window floor nothing is clipped. The Phone tab remains the first tab and first page.
- **Sidebar device switcher** (CR-15, supersedes the header menu of CR-1): a flat menu button centered in the sidebar pane header shows the selected device's name (or "No device") and opens a popover with the live device list (ready/unauthorized/offline) and "Add device...". Several devices can be listed; one is selected at a time. The selected device's name is not printed below the mockup.
- **Left sidebar** (collapsible): the sidebar header has [Remote input] at the start, the centered device switcher and [Commands] at the end (CR-44); the content holds the mockup, indicator rows (battery icon + %, USB/Wi-Fi link, Wi-Fi radio on/off, cellular signal + 4G/5G, Bluetooth on/off, notification bell + count), and two bottom shortcuts: **Send files** and **Install APKs** (CR-12; these open a file chooser and reuse the transfer queue, since drag-and-drop cannot target scrcpy's window). With only the companion link and no adb device, **Install APKs** first asks: *Set up wireless debugging* (opens Add device and pairs over Wi-Fi, so the APK really installs) or *Send the APK instead* (delivered to the phone's Downloads, installed there) — CR-39. The device name is not repeated under the mockup. The seven info groups live in the **Device details** dialog (CR-5), opened from the (i) button on a device row in the popover (CR-29). [Ring] sits outside the sidebar, just left of the [Sidebar] toggle in the content header (CR-44). Toggle: header button [Sidebar] and F9 (GNOME sidebar convention, verify). Open/closed state is saved. It opens automatically when a device is detected and closes when the last one leaves (wide windows only); a manual toggle wins until the next connection change. Default width TBD at M3.
- **Content:** `AdwViewSwitcher` pages Phone, Mirror, Terminal, Logs, centered in the content pane header while wide; medium and narrow windows reveal an `AdwViewSwitcherBar` at the bottom instead (icon with label below). [Ring], [Sidebar] and the single suggested [Mirroring]/[Stop] toggle sit at the header start (in that order) and [Menu] at the end in every mode. The Mirroring button is disabled while idle without a ready phone; with a session running it becomes **Stop** and ends scrcpy. Primary menu [Menu]: Shortcuts (S7), Toolchain (S6), Commands…, Remote input…, Plugins & Advanced…, Start at Login, About Taoot; the dialog items open their dialogs (CR-18). The sidebar header's [Remote input] and [Commands] buttons open the same dialogs. **Start at Login** is a stateful item backed by the desktop Background portal (CR-43): the checkbox changes only after the portal confirms, and mistakes show a toast without flipping it.
- **Narrow (≤ 720 sp):** the sidebar collapses (`AdwBreakpoint` sets `AdwOverlaySplitView:collapsed`; the split view does not collapse on its own) and slides in from the left as an overlay when [Sidebar] is pressed. The bottom tab bar remains visible.

## Wireframes (ASCII, structure only)
The W1-W3 drawings below predate CR-29/CR-30, CR-42 and CR-44: the built window now has two pane headers (Remote input + device switcher + Commands on the sidebar side; Ring + sidebar toggle + Mirroring/Stop, tabs and menu on the content side), no Mirroring card inside the Mirror tab, and no single title header; in medium and narrow windows the tabs sit in a bottom `AdwViewSwitcherBar` with the icon above the label.
**W1 — wide, sidebar open.** `v` expanded, `>` collapsed. The mockup is an illustration (phone shown; tablet variant below) and can animate for transfer status (CR-16).
```
+------------------------------------------------------------------------------+
| [Ring][Sidebar][Mirroring]  Mirror | Terminal | Logs  [Menu]                  |
+------------------------+-----------------------------------------------------+
| [Remote] [My phone ▾] [Commands] |                                             |
|      .---------.       | Mirror                                              |
|      | (o)     |       |                                                     |
|      |  phone  |       |                                                     |
|      '---------'       | Video                                           [v] |
|                        |   Max size   [1024          ]                       |
| [bat] 85%   [USB]      |   Output       450 × 1024 px                        |
| [wifi] On    [4G]      |   Bit rate   [8M            ]                       |
| [bt] Off     [bell] 3  |   Codec      [h264        v ]                       |
|      [Details]         | Audio                                           [>] |
|                        |   Codec      [h264        v ]                       |
|                        | Audio                                           [>] |
|                        | Camera                                          [>] |
|                        | Control                                         [>] |
|                        | Recording                                       [>] |
|                        | Window                                          [>] |
|                        | Advanced                                        [>] |
|                        | [Presets v]                                         |
+------------------------+-----------------------------------------------------+
```
**W2 — sidebar collapsed** (content takes the full width).
```
+------------------------------------------------------------------------------+
| [Ring][Sidebar][Mirroring]  Mirror | Terminal | Logs  [Menu]                  |
+------------------------------------------------------------------------------+
| Mirror (no Mirroring card; the header button starts/stops mirroring)          |
| (options use the full width; [Sidebar] re-opens the sidebar)                 |
+------------------------------------------------------------------------------+
```
**W3 — narrow:** content with the tabs in the bottom bar (left); sidebar overlay opened with [Sidebar] (right).
```
+----------------------------+   +----------------------------+
| [S] Taoot               [M]|   | [S] Taoot               [M]|
+----------------------------+   +------------------+---------+
| Video                 [>]  |   | [My phone ▾]     |:::::::::|
|                            |   |    .-------.     |:::::::::|
| Audio                 [>]  |   |    | (o)   |     |:::::::::|
| Control               [>]  |   |    '-------'     |:::::::::|
|                            |   | USB 85%          |:::::::::|
+----------------------------+   +------------------+---------+
| Phone Mirror Terminal Logs |   | Phone Mirror Terminal Logs |
+----------------------------+   +----------------------------+
```

## Screens
| ID | Screen | Content |
| --- | --- | --- |
| S0 | Empty state | `AdwStatusPage` "Connect your phone": enable Developer options + USB debugging; one "Add device" button opening S1; mockup/info hidden |
| S1 | Add device dialog | `AdwDialog`: mDNS-discovered pairing/connect services, manual address + pairing code, Connect, "Switch a USB device to wireless", and Saved devices (name + address, never a pairing code) |
| S2 | Device card + info | Sidebar: mockup, name, indicators, Details. The seven info groups are in the Device details dialog (CR-5) |
| S3 | Mirror | scrcpy options, presets, advanced options, Start/Stop; the exact argv goes to Logs (CR-2) |
| S4 | Terminal | adb command console (no interactive shell in v1, D2 closed) |
| S5 | Logs | Per-session scrcpy/adb output, bounded history, copy, clear |
| S6 | Toolchain | Menu → Toolchain: scrcpy and adb versions + paths, scrcpy-server path, adb port (5037, shared with the host adb server); re-check; a note says the tools ship with the app and updates arrive with the app (CR-40; the runtime download of CR-14 is removed) |
| S7 | Shortcuts | Menu → Shortcuts: reference for scrcpy keys and mouse gestures while mirroring (MOD is left Alt/Super by default); copied from the bundled 5.0 help |

### S2 Device card + info (R4, R5, R13)
- **Sidebar card:** four indicator lines under the mockup (CR-23): battery icon + level and state; Wi-Fi icon carrying the live 0-4 strength with the SSID; cellular icon carrying the live 0-4 level with the active SIM's carrier and generation; Bluetooth on/off and the notification bell + active count. The mockup sits above them (larger, centred). The device switcher lives in the sidebar pane header (CR-15/CR-30) and Ring lives outside the sidebar in the content header, left of the [Sidebar] toggle (CR-44); neither is under the mockup, and the device name is not repeated. Indicators refresh every 5 s from `core/live_info.rs` while the card is mapped (CR-17); the companion link replaces the source when available.
- **Transfer status (CR-16):** while a transfer runs the mockup screen switches to an animated phase page - sending files, installing an APK, working/loading, success, failure, or finished - and a [Show transfers] button appears under the mockup to reopen the queue for details and Retry.
- **Mockup**: brand-free illustration; no screenshot, no live image, but it animates for transfer status (CR-16). Variant by form factor: **Phone** or **Tablet** (wider, thinner bezel); unknown -> Phone. Always portrait in v1. Detection: `ro.build.characteristics` contains `tablet`, else smallest screen width (`wm size` + `wm density`) >= 600 dp (approx; verify on real devices).
- **Device details dialog** (opened from the (i) button on a device row in the popover, CR-29): one `AdwExpanderRow` per group, each row copyable: Device (name, model, manufacturer, serial) · System (Android version, API level, build, security patch) · Display (resolution, density, refresh rate) · Hardware (CPU ABI, RAM) · Battery (level, charging, temperature) · Storage (used/total) · Network (connection, IP). Device starts expanded. [Refresh] reloads info; expansion state is saved.
- Values come from `adb shell getprop`, `wm size`, `wm density`, `dumpsys battery`, `cmd notification list` (fallback `dumpsys notification`), `dumpsys telephony.registry`, `settings get global bluetooth_on`, `settings get global wifi_on`, `df`, `/proc/meminfo`; names vary by Android version, so **verify per field** and show "Unavailable" rather than fail.
- No device selected: a "No device selected" placeholder replaces the card.

### S3 Mirror (R2, R11)
There is no Mirroring card inside the tab (CR-44): the single suggested content-header **Mirroring** button starts scrcpy when a ready phone is selected and becomes **Stop** while a session runs; it is disabled while idle without a ready phone. Status, preset feedback and errors appear as toasts. Then `AdwExpanderRow` groups (approx; regenerate the real matrix from the bundled `scrcpy --help` in M5):
**Video** (max size with the resulting output resolution shown in pixels, bit rate, fps, codec, encoder, crop, orientation, display, virtual display W×H via `--new-display` (Android 12+), virtual/flex display, hwdec) · **Audio** (source, codec, bit rate, mute, duplication) · **Camera** (id, facing, size, zoom) · **Control** (no control, keyboard/mouse/gamepad mode, screen off, stay awake, show touches) · **Recording** (file, format, no playback, time limit, v4l2 sink: needs a sandbox permission, see States) · **Window** (title, borderless, on top, fullscreen) · **Advanced** (OTG, keep active, disable screensaver, no power on, window position/size, headless, background color, render fit, raw arguments split with shell-word rules and never run through a shell).
`--max-size` is scrcpy's only aspect-preserving size limit for the main display, so the page displays the calculated output pixels instead of pretending to accept W×H. An explicit W×H is offered only for a **virtual display** (`--new-display=WxH`), labelled as a separate display and Android 12+; it does not resize the phone's physical screen.
Also: named presets (Save/Load/Delete) stored in a GKeyFile under the app config dir (CR-10), running state with elapsed time, exit code + stderr tail on stop. The exact argv is written to Logs when a session starts (CR-2 removed the command preview section). Raw arguments live in Advanced and are split like a shell line but never run through a shell. scrcpy's in-window shortcuts stay in its own window.

### S4 Terminal (R3)
- Bound to the selected device (`adb -s <serial> ...`); the user types `install app.apk`, not `adb install ...`.
- Single console, no tabs: line input, history, output pane, copy/clear, cancel. One-shot `shell <cmd>` works; interactive `adb shell` is out of v1.
- Confirm (`AdwAlertDialog`) before `uninstall`, `reboot`, `sideload`, `shell rm`, `shell pm clear`, flashing and anything on the destructive-pattern list (one file; extending it is not a CR).

### Drag and drop (R8, R14, flagship)
- Whole window is a drop target; drag-over shows an overlay "Drop APK to install, or files/folders to copy, on <device>".
- `.apk` -> `adb -s <serial> install -r <file>`; several files queue; per-item row with status, result, adb message, "Retry". Popover (default off): downgrade `-d`, grant permissions `-g`, test packages `-t`.
- Files and folders (CR-11) -> `adb -s <serial> shell mkdir -p <destination>` then `adb -s <serial> push <source> <destination>`; default destination `/sdcard/Download`, editable in the drop panel. Folders are pushed recursively; an existing path is overwritten (adb semantics).
- Mixed drops are allowed: APKs install, everything else copies. No device -> toast "Connect a phone first".
- **Start closes the dialog (CR-16):** pressing Start dismisses the Transfers dialog at once; the sidebar mockup's screen then shows an animated illustration for the phase - file transfer, APK install, working/loading, success or failure - and a finished illustration when the queue drains. A compact status control under the mockup reopens the queue for details and Retry.

## Companion (M11, approved prototype)

R15, F13, F14. GSConnect is not required: Taoot implements the KDE Connect protocol over the LAN (CR-19) and falls back to adb polling for indicators when the link is absent.

**Implementation status (2026-12-03):** the Phone tab overview, the shared live state, the Ring button (now in the content header, CR-44) and the Plugins & Advanced dialog are built and verified on the phone. Plugin switches persist; switching one off stops its adb polling and shows Off. The overview cards open their own sub-pages (Notifications, Messages, Clipboard Manager, Telephony); each states the missing companion-link part and explains a plugin that is off on its own page. The Commands dialog manages a persisted list and runs a line on the phone through adb (add/delete/run, output in the dialog, destructive lines ask first); the Remote input dialog shows its switch and says the feature is not available yet. The **Link companion** page is built: it announces Taoot over UDP 1716 from each interface and directly to known addresses, lists phones from their UDP identity or the TCP connection they open, pairs with KDE Connect's TLS exchange (self-signed certificate, pinned peer certificate, verification key shown on both sides) and keeps Pair/Unpair, Connected/Offline and protocol version visible; **Connect by IP** covers networks that drop broadcasts. The link advertises only enabled plugins. Battery, cellular connectivity, the notification inbox (dismiss, reply, clear all), the text clipboard, telephony (call state and ringer mute), SMS (thread list, messages, send) and the Find phone ping are wired end to end, so their pages do real work; commands run over adb and the reverse direction uses KDE Connect's RunCommand plugin (phone triggers, the command runs here), and remote input has a documented portal design but stays disabled until it is built and verified.

### Navigation
- Main tabs: Mirror · Phone · Terminal · Logs.
- Hamburger menu: Shortcuts, Toolchain, **Commands…**, **Remote input…**, **Plugins & Advanced…**, About Taoot. The last three are dialogs.
- Sidebar header: **Remote input** at the start, centered device switcher, **Commands** at the end. Sidebar content: mockup, live indicators, Send files/Install APKs. **Ring** is in the content header just left of the [Sidebar] toggle (CR-44); it is disabled without the companion link or the Find phone plugin and its tooltip says why.
- Connection status is one line: `My phone · USB · Linked`; only `Link lost` is surfaced as a problem (Opsi B).

### Phone tab
- Overview cards (2 columns in wide mode, 1 column in medium and narrow): Battery (icon + level + charging), Connection (icon; Bluetooth On/Off, Wi-Fi SSID, active SIM carrier + generation with the live strength icon), Notifications (icon + count + latest), Clipboard (icon + preview + button), Messages (icon + button), Calls (icon + state + mute when ringing). Icons sit on their own left-aligned line; Battery and Notifications put theirs beside the number.
- Pages pushed from the cards: Notifications (dismiss, clear all), Messages (threads + send), Clipboard Manager (history, copy/send/pin/delete/clear), Telephony (call state, mute).
- Clipboard Manager is a Taoot-local history of synced items and what you send from here; GNOME Wayland does not let a normal app capture clipboard from other apps in the background.
- Telephony reports call state and mutes the ringer; it does not answer or hang up.

### Companion link (Phone tab)
- The **Link companion** page lists paired phones and phones heard on the network. Discovery sends the identity on UDP 1716 from every local interface, repeats it directly to every address already heard from, and remembers up to four phone addresses in `link.conf` so a restart does not need **Connect by IP** again. If no phone is found, the empty state reminds the user that GSConnect or KDE Connect on this computer keeps the phone's single companion link busy, so it should be disabled while pairing. Android answers by opening its TCP connection to the announced port, and the phone is listed from that first identity.
- Pairing works from either side. The requester shows the 8-hex verification key that both sides compute from the two certificates and the timestamp; the phone must accept it. The peer certificate is pinned, and **Unpair** forgets it.
- The identity advertises only the packet types of enabled plugins. Connected/Offline and the protocol version stay visible.
- Remote input is still disabled with **Not available yet**; everything else on the page is real.

### Dialogs
- **Commands**: two lists. **On the phone** — named phone shell lines (`input keyevent 26`); Run splits the line into arguments (no local shell), sends it as `adb shell` to the selected phone, asks first for destructive lines, and streams the output into the dialog. **On this computer** — commands offered to the paired phone through KDE Connect's built-in RunCommand plugin; the phone lists them and triggers one, which runs here as an argv split (never `sh -c`, C3), so pipes/redirection do not work. The phone's `setup` request opens this dialog. Offered commands run inside Taoot's Flatpak sandbox, so only programs the sandbox provides are available. The Commands plugin switch gates both.
- **Remote input**: enable switch, permission flow (RemoteDesktop portal on Wayland), status, instructions. The phone controls this computer as a trackpad/keyboard.
- **Plugins & Advanced**: plugin toggles (Battery, Connectivity, Notifications, Clipboard, Telephony, Commands, Find phone, SMS, Remote input) + device identity (name, ID, port, certificate) + copy fingerprint/reconnect/unpair. Turning a plugin off stops its data/actions and capability, not just the UI.

### Remote input (planned, not implemented)
- **Protocol (verified):** with the RemoteInput plugin on, Taoot advertises `kdeconnect.mousepad.request` as an incoming capability; on connect it sends `kdeconnect.mousepad.keyboardstate` with `{state: <bool>}` to tell the phone whether keyboard input is supported. Each packet carries `dx`/`dy` (float, pointer motion, or scroll amounts when `scroll: true`), the buttons `singleclick`/`doubleclick`/`middleclick`/`rightclick`/`singlehold`/`singlerelease`, `x`/`y` (absolute pointer), `key` (text to type), `specialKey` (index into KDE's key map) and the modifiers `alt`/`super`/`ctrl`/`shift`.
- **Injection:** through the `org.freedesktop.portal.RemoteDesktop` portal, which the GNOME runtime already provides: `CreateSession`, `SelectDevices` (pointer + keyboard), `Start` (with the window as parent, so the user sees one consent dialog), then `NotifyPointerMotion`, `NotifyPointerMotionAbsolute`, `NotifyPointerButton`, `NotifyPointerAxis(Discrete)`, `NotifyKeyboardKeycode`/`Keysym` (and `NotifyTouch*` if wanted). `ConnectToEIS` is the libei alternative. Talking to the portal needs either a small crate or GDBus; the choice is part of the implementation stage.
- **Safety:** inject only while the plugin switch is on and a portal session is active; end the session when the plugin is switched off, the link drops or the window closes. The switch stays disabled with **Not available yet** until this is implemented and verified on the phone.
- **Mapping:** motion/scroll/buttons/keys above map one-to-one to portal calls; `specialKey` uses the same key table as KDE's plugin so the phone's arrow/Home/Back/Close keys behave as expected.

### Rules
- A feature entry always opens its own page/dialog; a plugin-off state is shown inside it. Do not redirect to Plugins & Advanced (prototype bug).
- Indicators use the companion link when present; otherwise adb polling (CR-17). Battery/connectivity fall back to adb; features with no adb path are disabled with a reason.
- Wayland clipboard and remote input need portal-based access; the user consents once.

## States and edge cases
| State | Behaviour |
| --- | --- |
| adb/scrcpy missing or broken | Banner with cause + details; actions disabled |
| Device `unauthorized` / offline | Unauthorized: row + sidebar say "Allow USB debugging on the phone". Offline: row greyed, running session ends cleanly with a message |
| Option needs a sandbox permission (v4l2 sink; OTG if USB access proves insufficient) | Option stays visible, flagged; `AdwBanner`/dialog explains and shows a copyable `flatpak override --user --device=all io.github.Lurima12.Taoot`, then "restart the app". The app never changes permissions itself |
| Wireless IP/port changed | "Reconnect" in row menu; saved devices keep the name only, never the pairing code |
| scrcpy exit non-zero / install fails / adb server clash | Toast + Logs entry: exit code or adb's reason verbatim; clash gets its own message (K1, D7) |
| Plugin switched off | Its capability is not advertised, packets are ignored, background pollers/sessions stop, and its entry shows "plugin off" with a reason; never fake data |
| Companion link disconnected | Indicators fall back to adb where possible; link-only features are disabled with "Link companion"; the status line shows "Link lost" only when a link existed |
| Wayland clipboard / remote input | Clipboard history is Taoot-local and captures only synced items + manual sends; remote input uses the RemoteDesktop portal and needs a one-time user consent |
| Start at Login | Menu item asks `org.freedesktop.portal.Background.RequestBackground` to write or remove the host's `~/.config/autostart/io.github.Lurima12.Taoot.desktop` with `Exec=flatpak run --command=taoot io.github.Lurima12.Taoot --hidden`. Hidden startup creates the window without presenting it so the companion link runs in the background; launching hidden while Taoot is already running exits silently, and normal activation presents the existing window. A portal failure or refusal keeps the checkbox at its last confirmed state and shows a toast |

## Accessibility and copy
Full keyboard navigation (sidebar toggle included); labels on icon-only buttons; mockup has an accessible description (form factor, model, connection); no meaning by colour alone. Copy is English only, gettext-wrapped (`po/`).

## Acceptance checklist
- [ ] R1/R10 native look, light + dark, wide + narrow; no non-English UI text
- [ ] R2 option matrix complete (C2) · R3 console + shell, destructive commands confirmed
- [ ] R4/R5/R13 sidebar: phone or tablet illustration + info, collapses (sidebar and groups), state remembered, left overlay on narrow
- [ ] R6/R7 USB live add/remove; pair, connect, switch-to-wireless on a real Android 11+ phone
- [ ] R8 APK drop installs, failures readable · R9 `.flatpak` runs on a clean user
- [ ] R11 mirroring opens scrcpy's own window · R12 two devices listed, one selected, one mirroring session
