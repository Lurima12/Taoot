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
| `--audio-bit-rate` | Advanced → Additional arguments | raw |
| `--audio-buffer` | Advanced → Additional arguments | raw |
| `--audio-codec` | Advanced → Additional arguments | raw |
| `--audio-codec-options` | Advanced → Additional arguments | raw |
| `--audio-dup` | Advanced → Additional arguments | raw |
| `--audio-encoder` | Advanced → Additional arguments | raw |
| `--audio-output-buffer` | Advanced → Additional arguments | raw |
| `--audio-source` | Advanced → Additional arguments | raw |
| `--background-color` | Advanced → Additional arguments | raw |
| `--camera-ar` | Advanced → Additional arguments | raw |
| `--camera-facing` | Advanced → Additional arguments | raw |
| `--camera-fps` | Advanced → Additional arguments | raw |
| `--camera-high-speed` | Advanced → Additional arguments | raw |
| `--camera-id` | Advanced → Additional arguments | raw |
| `--camera-size` | Advanced → Additional arguments | raw |
| `--camera-torch` | Advanced → Additional arguments | raw |
| `--camera-zoom` | Advanced → Additional arguments | raw |
| `--capture-orientation` | Advanced → Additional arguments | raw |
| `--crop` | Advanced → Additional arguments | raw |
| `--disable-screensaver` | Advanced → Additional arguments | raw |
| `--display-id` | Advanced → Additional arguments | raw |
| `--display-ime-policy` | Advanced → Additional arguments | raw |
| `--display-orientation` | Advanced → Additional arguments | raw |
| `--flex-display` | Advanced → Additional arguments | raw |
| `--force-adb-forward` | Advanced → Additional arguments | raw |
| `--fullscreen` | Window → Fullscreen | UI |
| `--gamepad` | Advanced → Additional arguments | raw |
| `--help` | CLI only (`scrcpy --help`) | app |
| `--hwdec` | Advanced → Additional arguments | raw |
| `--ignore-video-encoder-constraints` | Advanced → Additional arguments | raw |
| `--keep-active` | Advanced → Additional arguments | raw |
| `--keyboard` | Advanced → Additional arguments | raw |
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
| `--mouse` | Advanced → Additional arguments | raw |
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
| `--no-playback` | Advanced → Additional arguments | raw |
| `--no-power-on` | Advanced → Additional arguments | raw |
| `--no-terminal-title` | Advanced → Additional arguments | raw |
| `--no-vd-destroy-content` | Advanced → Additional arguments | raw |
| `--no-vd-system-decorations` | Advanced → Additional arguments | raw |
| `--no-video` | Advanced → Additional arguments | raw |
| `--no-video-playback` | Advanced → Additional arguments | raw |
| `--no-window` | Advanced → Additional arguments | raw |
| `--no-window-aspect-ratio-lock` | Advanced → Additional arguments | raw |
| `--orientation` | Advanced → Additional arguments | raw |
| `--otg` | Advanced → Additional arguments | raw |
| `--pause-on-exit` | Advanced → Additional arguments | raw |
| `--port` | Advanced → Additional arguments | raw |
| `--power-off-on-close` | Window → Turn the device screen off on close | UI |
| `--prefer-text` | Advanced → Additional arguments | raw |
| `--print-fps` | Advanced → Additional arguments | raw |
| `--push-target` | Advanced → Additional arguments | raw |
| `--raw-key-events` | Advanced → Additional arguments | raw |
| `--record` | Advanced → Additional arguments | raw |
| `--record-format` | Advanced → Additional arguments | raw |
| `--record-orientation` | Advanced → Additional arguments | raw |
| `--render-driver` | Advanced → Additional arguments | raw |
| `--render-fit` | Advanced → Additional arguments | raw |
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
| `--time-limit` | Advanced → Additional arguments | raw |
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
| `--video-source` | Advanced → Additional arguments | raw |
| `--window-borderless` | Window → Hide the window title bar | UI |
| `--window-height` | Advanced → Additional arguments | raw |
| `--window-title` | Window → Window title | UI |
| `--window-width` | Advanced → Additional arguments | raw |
| `--window-x` | Advanced → Additional arguments | raw |
| `--window-y` | Advanced → Additional arguments | raw |
