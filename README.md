# Taoot

A native GNOME front-end for [scrcpy](https://github.com/Genymobile/scrcpy).

Taoot lists the Android devices attached to your computer, shows their state, and
launches scrcpy in its own window. It does not re-implement mirroring: it builds
scrcpy's command line and shows the output. On top of that it offers a device
panel with live phone data and a companion link that speaks the KDE Connect
protocol, so the GSConnect extension is not required.

> **Status: functional preview (0.1.0).** Device handling, mirroring, options,
> wireless pairing, transfers, the adb console and the phone panel are built.
> The companion link is implemented; pairing a phone and the link features are
> being verified live. See [`PROGRESS.md`](PROGRESS.md) for the exact state and
> [`DESIGN.md`](DESIGN.md) for the intended behaviour.

## What works today

- **Devices** — live list over USB using `adb track-devices` (ready /
  unauthorized / offline), a device popover, a saved-device list, and a sidebar
  mockup with live indicators (battery and charging, Wi-Fi RSSI, cellular
  generation and bars, notification count, Bluetooth and Wi-Fi radios).
- **Mirroring** — scrcpy runs in its own window; the Mirror page exposes the
  full option set, named presets, an explicit virtual display on Android 12+,
  raw extra arguments, and writes the exact command line to Logs.
- **Wireless** — switch a USB device to TCP, add a device by address, and pair
  over Wi-Fi; `adb` keys and addresses are kept under the app's own data.
- **Transfers** — Send files and Install APKs from the sidebar, drag and drop
  onto the window, with a progress dialog and animated sidebar status.
- **adb console** — one-shot adb commands with history, a destructive-command
  confirmation for `rm`, `reboot`, `pm clear`, `su`, and similar, and streamed
  output. No interactive shell.
- **Phone tab** — an overview of battery, connection and notifications, plus
  sub-pages for the notification inbox (dismiss / reply / clear), messages
  (threads and sending), the clipboard, and call state with ringer mute.
- **Companion link** — Taoot implements KDE Connect itself (discovery, TLS
  pairing with a pinned certificate and a shared verification key, capability
  negotiation) for battery, connectivity, notifications, clipboard, telephony,
  SMS and Find phone. Phones are also reachable with **Connect by IP** when a
  network drops discovery broadcasts.
- **Commands** — two lists: commands that run **on the phone** over `adb shell`,
  and commands **offered to the phone** through KDE Connect's run-command
  plugin, which run on this computer.

**Not available yet:** remote input (using the phone as a trackpad and
keyboard). Its dialog says so instead of pretending to work.

## Requirements

- Linux with Flatpak
- The GNOME 50 runtime and SDK (`org.gnome.Platform//50`, `org.gnome.Sdk//50`)
  and `org.freedesktop.Sdk.Extension.rust-stable//25.08`
- An Android phone with **Developer options** and **USB debugging** enabled
- Internet access for the first install (the pinned scrcpy release and adb are
  downloaded once)

## Build and install

```sh
flatpak install --user org.gnome.Platform//50 org.gnome.Sdk//50 \
  org.freedesktop.Sdk.Extension.rust-stable//25.08

flatpak-builder --user --install --force-clean \
  --state-dir=/tmp/taoot-state --repo=/tmp/taoot-repo \
  /tmp/taoot-build build-aux/io.github.Lurima12.Taoot.json

flatpak run io.github.Lurima12.Taoot
```

The first install downloads the pinned scrcpy release tarball (sha256 verified)
and unpacks it into `/app/extra`. The application build itself runs offline from
`build-aux/cargo-sources.json`.

`scripts/build-flatpak.sh` runs the same build and writes a `Taoot.flatpak`
bundle you can copy to another machine (which still needs
`org.gnome.Platform//50`):

```sh
scripts/build-flatpak.sh
flatpak install --user ./Taoot.flatpak
```

Uninstall with `flatpak uninstall --user io.github.Lurima12.Taoot`.

## Companion link

The companion link is Taoot's own implementation of the KDE Connect protocol. It
does not call GSConnect, and the GSConnect extension can stay installed — but a
phone keeps one companion link busy, so **disable GSConnect or KDE Connect on this
computer while pairing with Taoot**, and re-enable it afterwards if you want it.

- Discovery uses UDP 1716 from every local interface and repeats the
  announcement directly to addresses that answered before; **Connect by IP** on
  the Link companion page covers networks that drop broadcasts.
- Pairing shows the same eight-digit verification key on both screens; the phone
  must accept it. The peer certificate is pinned after pairing.
- The identity advertises only the packet types of the plugins you enable in
  **Plugins & Advanced**, and switching a plugin off stops its work.
- Commands offered to the phone run **inside the Flatpak sandbox**, so only
  programs the sandbox provides are available, and — because Taoot never uses a
  shell — pipes and redirection are not supported.

## Sandbox permissions

| Permission | Why |
| --- | --- |
| `--share=network` | adb talks to the phone, and the companion link uses UDP/TCP on the LAN |
| `--device=usb` | adb needs raw USB access to the phone |
| `--device=dri` | scrcpy renders its window with hardware acceleration |
| `--socket=wayland`, `--socket=fallback-x11` | scrcpy opens its own window |
| `--socket=pulseaudio` | scrcpy plays the phone's audio |
| `--share=ipc` | shared memory for the display |
| `--talk-name=org.mpris.MediaPlayer2.*` | Multimedia control lists and drives the desktop's MPRIS players for the phone |

Taoot uses adb's standard port 5037. Only one adb server can own a USB device, so
Taoot shares the port with any adb server you already run, and adb replaces a
server whose version differs. Any local process that can reach
`127.0.0.1:5037` can control the phone — that is how adb works, not something
specific to Taoot.

## Development

Rust checks run inside the SDK so they use the same GTK and libadwaita as the
Flatpak. The checks are offline once the crate cache exists:

```sh
flatpak run --user --filesystem=$PWD --filesystem=/tmp --command=sh org.gnome.Sdk//50 -c \
  'export PATH=/usr/lib/sdk/rust-stable/bin:$PATH; export CARGO_HOME=/tmp/taoot-cargo-home; \
   cd '"$PWD"'; cargo fmt --check && cargo clippy --all-targets --offline -- -D warnings && cargo test --offline'
```

After changing `Cargo.lock`, regenerate the offline crate list:

```sh
flatpak-cargo-generator -o build-aux/cargo-sources.json Cargo.lock
```

The spec pack lives next to the code: [`AGENTS.md`](AGENTS.md) (rules),
[`DESIGN.md`](DESIGN.md) (UX), [`CRITERIA.md`](CRITERIA.md) (quality gates),
[`ARCHITECTURE.md`](ARCHITECTURE.md) (technical plan),
[`PROGRESS.md`](PROGRESS.md) (state) and [`CHANGELOG.md`](CHANGELOG.md).

## Credits

- [scrcpy](https://github.com/Genymobile/scrcpy) by Genymobile and Romain Vimont
  (Apache-2.0) does the mirroring.
- `adb` comes from Android platform-tools (Google).
- Built with GTK 4 and libadwaita.

Taoot is an unofficial front-end. It is not affiliated with or endorsed by
Genymobile or Google. Android is a trademark of Google LLC.

## License

GPL-3.0-or-later — see [`LICENSE`](LICENSE).
