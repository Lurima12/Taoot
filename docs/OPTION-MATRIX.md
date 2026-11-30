# scrcpy 5.0 option matrix

Source: `docs/scrcpy-help-5.0.txt`, copied from the bundled binary:

```
flatpak run --command=sh io.github.Lurima12.Tumbu -c '/app/extra/scrcpy --help' > docs/scrcpy-help-5.0.txt
```

C2 gate: `python3 scripts/check_option_matrix.py` fails when a long option in the help has no row (or a row is stale).

- **UI** — dedicated control in the Mirror page.
- **app** — used by Tumbu itself (version check, help).
- **raw** — reachable through the Advanced → Additional arguments field (shell-like split, never a shell).

| Option | Control | Status |
| --- | --- | --- |
| `--always-on-top` | Window → Always on top | UI |
| `--angle` | Advanced → Additional arguments | raw |
| `--audio-bit-rate` | Audio → Audio bit rate | UI |
| `--audio-buffer` | Advanced → Additional arguments | raw |
| `--audio-codec` | Audio → Audio codec | UI |
| `--audio-codec-options` | Advanced → Additional arguments | raw |
| `--audio-dup` | Audio → Duplicate audio | UI |
| `--audio-encoder` | Advanced → Additional arguments | raw |
| `--audio-output-buffer` | Advanced → Additional arguments | raw |
| `--audio-source` | Audio → Audio source | UI |
| `--background-color` | Window → Background color | UI |
| `--camera-ar` | Advanced → Additional arguments | raw |
| `--camera-facing` | Camera → Camera facing | UI |
| `--camera-fps` | Camera → Camera FPS | UI |
| `--camera-high-speed` | Camera → High-speed camera mode | UI |
| `--camera-id` | Camera → Camera id | UI |
| `--camera-size` | Camera → Camera size | UI |
| `--camera-torch` | Camera → Camera torch | UI |
| `--camera-zoom` | Camera → Camera zoom | UI |
| `--capture-orientation` | Advanced → Additional arguments | raw |
| `--crop` | Advanced → Additional arguments | raw |
| `--disable-screensaver` | Device control → Disable the screensaver | UI |
| `--display-id` | Advanced → Additional arguments | raw |
| `--display-ime-policy` | Advanced → Additional arguments | raw |
| `--display-orientation` | Advanced → Additional arguments | raw |
| `--flex-display` | Advanced → Additional arguments | raw |
| `--force-adb-forward` | Advanced → Additional arguments | raw |
| `--fullscreen` | Window → Fullscreen | UI |
| `--gamepad` | Device control → Gamepad mode | UI |
| `--help` | CLI only (`scrcpy --help`) | app |
| `--hwdec` | Advanced → Additional arguments | raw |
| `--ignore-video-encoder-constraints` | Advanced → Additional arguments | raw |
| `--keep-active` | Device control → Keep active | UI |
| `--keyboard` | Device control → Keyboard mode | UI |
| `--kill-adb-on-close` | Advanced → Additional arguments | raw |
| `--legacy-paste` | Advanced → Additional arguments | raw |
| `--list-apps` | Advanced → Additional arguments | raw |
| `--list-camera-sizes` | Advanced → Additional arguments | raw |
| `--list-cameras` | Advanced → Additional arguments | raw |
| `--list-displays` | Advanced → Additional arguments | raw |
| `--list-encoders` | Advanced → Additional arguments | raw |
| `--max-fps` | Video → Max frame rate | UI |
| `--max-size` | Video → Max size | UI |
| `--min-size-alignment` | Advanced → Additional arguments | raw |
| `--mouse` | Device control → Mouse mode | UI |
| `--mouse-bind` | Advanced → Additional arguments | raw |
| `--new-display` | Virtual display → Use a virtual display | UI |
| `--no-audio` | Audio → Forward audio (off) | UI |
| `--no-audio-playback` | Advanced → Additional arguments | raw |
| `--no-cleanup` | Advanced → Additional arguments | raw |
| `--no-clipboard-autosync` | Advanced → Additional arguments | raw |
| `--no-control` | Device control → Control the device (off) | UI |
| `--no-downsize-on-error` | Advanced → Additional arguments | raw |
| `--no-key-repeat` | Advanced → Additional arguments | raw |
| `--no-mipmaps` | Advanced → Additional arguments | raw |
| `--no-mouse-hover` | Advanced → Additional arguments | raw |
| `--no-playback` | Recording → Record only | UI |
| `--no-power-on` | Device control → Do not power the device on | UI |
| `--no-terminal-title` | Advanced → Additional arguments | raw |
| `--no-vd-destroy-content` | Advanced → Additional arguments | raw |
| `--no-vd-system-decorations` | Advanced → Additional arguments | raw |
| `--no-video` | Advanced → Additional arguments | raw |
| `--no-video-playback` | Advanced → Additional arguments | raw |
| `--no-window` | Window → No scrcpy window | UI |
| `--no-window-aspect-ratio-lock` | Advanced → Additional arguments | raw |
| `--orientation` | Advanced → Additional arguments | raw |
| `--otg` | Device control → OTG mode | UI |
| `--pause-on-exit` | Advanced → Additional arguments | raw |
| `--port` | Advanced → Additional arguments | raw |
| `--power-off-on-close` | Window → Turn the device screen off on close | UI |
| `--prefer-text` | Advanced → Additional arguments | raw |
| `--print-fps` | Advanced → Additional arguments | raw |
| `--push-target` | Advanced → Additional arguments | raw |
| `--raw-key-events` | Advanced → Additional arguments | raw |
| `--record` | Recording → Record to file | UI |
| `--record-format` | Recording → Record format | UI |
| `--record-orientation` | Advanced → Additional arguments | raw |
| `--render-driver` | Advanced → Additional arguments | raw |
| `--render-fit` | Window → Render fit | UI |
| `--require-audio` | Advanced → Additional arguments | raw |
| `--screen-off-timeout` | Advanced → Additional arguments | raw |
| `--select-tcpip` | Advanced → Additional arguments | raw |
| `--select-usb` | Advanced → Additional arguments | raw |
| `--serial` | Header device menu (`-s`) | UI |
| `--shortcut-mod` | Advanced → Additional arguments | raw |
| `--show-touches` | Device control → Show touches | UI |
| `--start-app` | Advanced → Additional arguments | raw |
| `--stay-awake` | Device control → Keep the device awake | UI |
| `--tcpip` | Advanced → Additional arguments | raw |
| `--time-limit` | Recording → Time limit | UI |
| `--tunnel-host` | Advanced → Additional arguments | raw |
| `--tunnel-port` | Advanced → Additional arguments | raw |
| `--turn-screen-off` | Device control → Turn the screen off when mirroring starts | UI |
| `--v4l2-buffer` | Advanced → Additional arguments | raw |
| `--v4l2-sink` | Advanced → Additional arguments | raw |
| `--verbosity` | Advanced → Additional arguments | raw |
| `--version` | Toolchain dialog (`scrcpy --version`) | app |
| `--video-bit-rate` | Video → Bit rate | UI |
| `--video-buffer` | Advanced → Additional arguments | raw |
| `--video-codec` | Video → Video codec | UI |
| `--video-codec-options` | Advanced → Additional arguments | raw |
| `--video-encoder` | Advanced → Additional arguments | raw |
| `--video-source` | Camera → Mirror the camera | UI |
| `--window-borderless` | Window → Hide the window title bar | UI |
| `--window-height` | Window → Window height | UI |
| `--window-title` | Window → Window title | UI |
| `--window-width` | Window → Window width | UI |
| `--window-x` | Window → Window X | UI |
| `--window-y` | Window → Window Y | UI |
