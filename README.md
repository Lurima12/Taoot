# Tumbu

A native GNOME front-end for [scrcpy](https://github.com/Genymobile/scrcpy).

> **Work in progress.** Device discovery over USB works today. Mirroring, options,
> wireless pairing and APK install are built milestone by milestone — see
> [`PROGRESS.md`](PROGRESS.md) for the current state and [`DESIGN.md`](DESIGN.md)
> for what the finished app should do.

Tumbu lists the Android devices attached to your computer, shows their state, and
launches scrcpy in its own window. It does not re-implement mirroring: it builds
scrcpy's command line and shows the output.

## What works today

- Live device list over USB using `adb track-devices`, with ready / unauthorized /
  offline states
- Empty state with USB-debugging steps
- Toolchain dialog: bundled scrcpy and adb versions, paths and the adb port
- scrcpy 5.0 and adb 37.0.1, provisioned at install time by Flatpak `extra-data`

## Requirements

- Linux with Flatpak
- The GNOME 50 runtime and SDK (`org.gnome.Platform//50`, `org.gnome.Sdk//50`)
  and `org.freedesktop.Sdk.Extension.rust-stable//25.08`
- An Android phone with **Developer options** and **USB debugging** enabled

## Build and install

```sh
flatpak install --user org.gnome.Platform//50 org.gnome.Sdk//50 \
  org.freedesktop.Sdk.Extension.rust-stable//25.08

flatpak-builder --user --install --force-clean \
  --state-dir=/tmp/tumbu-state --repo=/tmp/tumbu-repo \
  /tmp/tumbu-build build-aux/io.github.Lurima12.Tumbu.json

flatpak run io.github.Lurima12.Tumbu
```

The first install downloads the pinned scrcpy release tarball (17.9 MB, sha256
verified) and unpacks it into `/app/extra`. The application build itself runs
offline from `build-aux/cargo-sources.json`.

Uninstall with `flatpak uninstall --user io.github.Lurima12.Tumbu`.

## Sandbox permissions

| Permission | Why |
| --- | --- |
| `--share=network` | adb talks to the phone and to its local server on `127.0.0.1:5037` |
| `--device=usb` | adb needs raw USB access to the phone |
| `--device=dri` | scrcpy renders its window with hardware acceleration |
| `--socket=wayland`, `--socket=fallback-x11` | scrcpy opens its own window |
| `--socket=pulseaudio` | scrcpy plays the phone's audio |
| `--share=ipc` | shared memory for the display |

Tumbu uses adb's standard port 5037. Only one adb server can own a USB device, so
Tumbu shares the port with any adb server you already run, and adb replaces a
server whose version differs. Any local process that can reach
`127.0.0.1:5037` can control the phone — that is how adb works, not something
specific to Tumbu.

## Development

Rust checks run inside the SDK so they use the same GTK and libadwaita as the
Flatpak:

```sh
flatpak run --filesystem=$PWD --command=sh org.gnome.Sdk//50 -c \
  'export PATH=/usr/lib/sdk/rust-stable/bin:$PATH; cd '"$PWD"'; \
   cargo fmt --check && cargo clippy --all-targets -- -D warnings && cargo test'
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

Tumbu is an unofficial front-end. It is not affiliated with or endorsed by
Genymobile or Google. Android is a trademark of Google LLC.

## License

GPL-3.0-or-later — see [`LICENSE`](LICENSE).
