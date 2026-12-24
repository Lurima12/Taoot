# Taoot

**Mirror and control your Android phone from a clean, native GNOME app.**

Taoot is a friendly desktop companion for [scrcpy](https://github.com/Genymobile/scrcpy). It finds your phone, launches the mirror in scrcpy's own window with the options you need, and adds a live phone panel, wireless setup, file and APK transfers, an adb console, and a built-in KDE Connect companion link — no GSConnect extension required.

> **Current release: 0.1.0.** Taoot is an early public release and is still evolving. New versions will be published on the [Releases](https://github.com/Lurima12/Taoot/releases) page.

## Install

Taoot ships as a Flatpak. You need Flatpak 1.16 or newer (required for USB access) and the GNOME 50 runtime.

1. Download **`Taoot.flatpak`** from the [latest release](https://github.com/Lurima12/Taoot/releases/latest).
2. Install it — from a terminal or by opening the file in GNOME Software:

```sh
flatpak install --user ./Taoot.flatpak
```

If the GNOME 50 runtime is not installed yet, add Flathub once first:

```sh
flatpak remote-add --user --if-not-exists flathub https://flathub.org/repo/flathub.flatpakrepo
flatpak install --user flathub org.gnome.Platform//50
```

3. Start **Taoot** from your app grid, or run:

```sh
flatpak run io.github.Lurima12.Taoot
```

To uninstall:

```sh
flatpak uninstall --user io.github.Lurima12.Taoot
```

### Automatic updates from the signed repository

Taoot also publishes a signed Flatpak repository on GitHub Pages, so you can install once and get future versions with `flatpak update`:

```sh
flatpak remote-add --user --if-not-exists taoot https://lurima12.github.io/Taoot/Taoot.flatpakrepo
flatpak install --user taoot io.github.Lurima12.Taoot
flatpak update --user
```

The repository is signed with Taoot's release key, published at
[`Taoot-release-key.asc`](https://lurima12.github.io/Taoot/Taoot-release-key.asc).
The [repository page](https://lurima12.github.io/Taoot/) has the same commands and links.

## Quick start

1. **Prepare your phone.** Open *Settings → About phone* and tap *Build number* seven times to enable Developer options. Turn on **USB debugging** in *Developer options*.
2. **Plug your phone in** with a USB cable and accept the "Allow USB debugging" prompt on the phone.
3. **Open Taoot.** Your phone appears in the device switcher in the sidebar header. If the sidebar is hidden, click the sidebar button in the header.
4. **Start mirroring.** Press **Mirroring** in the header. scrcpy opens in its own window, and the same button becomes **Stop** while the mirror is running.
5. **Explore the tabs.** *Phone* shows live battery, connection and notifications; *Mirror* holds presets and scrcpy options; *Terminal* is a one-shot adb console; *Logs* keeps session output.

Want to cut the cable? Use **Add device** in the device switcher to pair over Wi-Fi or switch a USB phone to wireless adb. For the full companion experience, open the *Phone* tab and choose **Link companion**.

## What you can do

- **Mirror your phone** — scrcpy runs in its own window with the full option set: resolution and bit rate, codecs, audio, camera, recording, window behaviour, a virtual display on Android 12+, named presets, and raw extra arguments. The exact command is written to *Logs*.
- **See phone status at a glance** — the sidebar shows the phone mockup with live battery, Wi-Fi, cellular signal, Bluetooth and notification indicators; the *Phone* tab adds a dashboard with battery, connection, notification, clipboard, message and call cards.
- **Stay in touch with the companion link** — Taoot implements KDE Connect itself: pair once and get notifications (dismiss, reply), SMS/MMS conversations (including RCS business chats), two-way clipboard, telephony state, and a **Ring** button to find your phone. Link companion discovery works over your local network and includes **Connect by IP** for networks that block broadcasts.
- **Send files and install APKs** — drag and drop files onto the Taoot window, or use **Send files** / **Install APKs** in the sidebar. With USB, adb handles installs and pushes. Without USB, the companion link can deliver files over Wi-Fi; **Install APKs** also offers to set up wireless debugging so installs can still run over adb.
- **Run commands both ways** — the *Terminal* tab is a one-shot adb console with history, streamed output, and a confirmation before destructive commands. The **Commands** dialog manages named commands that run on the phone, plus commands the phone can trigger on this computer.
- **Control from the phone** — with the Remote input plugin enabled and permission granted, your phone can act as a trackpad and keyboard, present slides with its motion sensors, and control the computer's media players.
- **Start quietly at login** — enable **Start at Login** in the main menu to keep the companion link ready in the background without opening a window.
- **Works at any window size** — wide, medium and narrow layouts rearrange the tabs, sidebar and cards so everything stays usable down to 400×540.

The header keeps the controls you reach for most within easy reach: **Ring**, the **Sidebar** toggle and **Mirroring/Stop** on the left; **Remote input** and **Commands** flank the device switcher in the sidebar header; the view tabs and main menu stay in the content header.

## Companion link

Taoot speaks the KDE Connect protocol directly, so you do not need the GSConnect extension. Your phone only keeps one companion link busy at a time: **disable GSConnect or KDE Connect on this computer while pairing with Taoot**, then re-enable it afterwards if you like.

- **Pairing** shows the same eight-character verification key on both screens; accept it on the phone. The peer certificate is pinned after pairing.
- **Plugins & Advanced** controls which capabilities Taoot advertises. Switching a plugin off stops its work as well as hiding its data.
- Discovery uses UDP 1716 on the local network. **Connect by IP** works when broadcast discovery is blocked. All link traffic stays on your network — no cloud account or relay is involved.

## Privacy and permissions

Taoot runs entirely on your computer. It has no telemetry, no account, and no cloud service. adb keys and companion-link certificates stay in Taoot's local app data, never in this repository.

| Permission | Why Taoot asks for it |
| --- | --- |
| Network | adb over Wi-Fi and the companion link on your local network |
| USB device access | adb needs raw USB access to talk to your phone |
| GPU / DRI | scrcpy renders the mirror efficiently |
| Wayland / X11 + shared memory | scrcpy opens its own window |
| PulseAudio | scrcpy plays the phone's audio |
| MPRIS player access | the phone can list and control media players on this computer |

Taoot uses adb's standard port **5037**. It shares the port with any adb server you already run and lets adb replace a mismatched version. As with any adb server, local processes that can reach `127.0.0.1:5037` can control the connected phone.

Some scrcpy options (for example v4l2 recording) need permissions Taoot does not request by default. Taoot tells you the exact `flatpak override` command instead of changing permissions behind your back.

## Troubleshooting

- **No phone in the list** — check the USB cable, enable USB debugging, and accept the prompt on the phone. If it still does not appear, unplug and reconnect, or run `adb devices` from the *Terminal* tab to see what adb reports.
- **The Mirroring button is disabled** — select a connected phone that is in the *ready* state first. While a mirror is running, the button becomes **Stop**.
- **The phone is not found by Link companion** — make sure both devices are on the same network and that GSConnect or KDE Connect is disabled on this computer while pairing. Use **Connect by IP** if your network blocks discovery broadcasts.
- **An APK will not install over the link alone** — the companion link can send the APK to Downloads, but installing it needs adb. Use **Set up wireless debugging** or connect USB.

## Build from source

For contributors and packagers. The Flatpak manifest builds scrcpy 5.0 and adb 37.0.1 from source, so the first build takes a while and needs network access for the cache; later builds reuse the cache.

```sh
flatpak install --user org.gnome.Platform//50 org.gnome.Sdk//50 \
  org.freedesktop.Sdk.Extension.rust-stable//25.08

scripts/build-flatpak.sh
flatpak install --user ./Taoot.flatpak
```

Run the Rust checks inside the GNOME SDK so they match the shipped GTK and libadwaita:

```sh
flatpak run --user --filesystem=$PWD --filesystem=/tmp --command=sh org.gnome.Sdk//50 -c \
  'export PATH=/usr/lib/sdk/rust-stable/bin:$PATH; export CARGO_HOME=/tmp/taoot-cargo-home; \
   cd '"$PWD"'; cargo fmt --check && cargo clippy --all-targets --offline -- -D warnings && cargo test --offline'
```

After changing `Cargo.lock`, regenerate the offline crate list with `flatpak-cargo-generator -o build-aux/cargo-sources.json Cargo.lock`.

Project notes live alongside the code: [`DESIGN.md`](DESIGN.md) describes the user experience, [`ARCHITECTURE.md`](ARCHITECTURE.md) the technical layout, [`CRITERIA.md`](CRITERIA.md) the quality gates, [`PROGRESS.md`](PROGRESS.md) the current state, [`CHANGELOG.md`](CHANGELOG.md) the history, and [`AGENTS.md`](AGENTS.md) the working rules.

### Releases and signing

Every version is tagged and published on the [Releases](https://github.com/Lurima12/Taoot/releases) page with its `Taoot.flatpak` bundle and checksum. The same release is exported to the signed Flatpak repository at [lurima12.github.io/Taoot](https://lurima12.github.io/Taoot/) (configured by `Taoot.flatpakrepo` in the `gh-pages` branch). Maintainers can regenerate the repository locally with `scripts/build-flatpak.sh` by setting `TAOOT_REPO_URL=https://lurima12.github.io/Taoot/repo` and `TAOOT_GPG_KEY=<release-key-fingerprint>`; the script writes `Taoot.flatpak`, `Taoot.flatpakrepo` and the repository directory. After updating the version, CHANGELOG and metainfo and building the bundle, `scripts/publish-release.sh VERSION` tags the commit, creates the GitHub release with the bundle and checksum, and uses the matching CHANGELOG section as release notes.

## Credits

- [scrcpy](https://github.com/Genymobile/scrcpy) by Genymobile and Romain Vimont (Apache-2.0) does the mirroring.
- `adb` comes from Android platform-tools (Google).
- Built with GTK 4 and libadwaita.

Taoot is an unofficial front-end. It is not affiliated with or endorsed by Genymobile or Google. Android is a trademark of Google LLC.

## License

GPL-3.0-or-later — see [`LICENSE`](LICENSE).
