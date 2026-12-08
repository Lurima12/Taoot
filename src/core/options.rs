// SPDX-License-Identifier: GPL-3.0-or-later

//! Typed scrcpy options and the pure argument builder (M4).
//!
//! Every flag below is copied from the bundled `scrcpy --help` (5.0). M4 ships
//! the common options; M5 adds the rest of the matrix (C2). `to_args` is pure:
//! the UI state is the only input and the result is a vector passed to
//! `Command::arg`, never to a shell (C3).

use std::fmt;

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum VideoCodec {
    #[default]
    H264,
    H265,
    Av1,
    Vp8,
    Vp9,
}

impl VideoCodec {
    pub const ALL: [Self; 5] = [Self::H264, Self::H265, Self::Av1, Self::Vp8, Self::Vp9];

    /// Value accepted by `--video-codec` (verified in `scrcpy --help`).
    pub fn flag(self) -> &'static str {
        match self {
            Self::H264 => "h264",
            Self::H265 => "h265",
            Self::Av1 => "av1",
            Self::Vp8 => "vp8",
            Self::Vp9 => "vp9",
        }
    }

    pub fn from_flag(value: &str) -> Option<Self> {
        Self::ALL.into_iter().find(|codec| codec.flag() == value)
    }
}

impl fmt::Display for VideoCodec {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.write_str(self.flag())
    }
}

/// Common mirroring options (DESIGN S3, M4 slice).
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct ScrcpyOptions {
    /// `-m, --max-size`; `None` keeps scrcpy's native size.
    pub max_size: Option<u32>,
    /// `-b, --video-bit-rate`, for example `8M`; `None` keeps scrcpy's default.
    pub video_bit_rate: Option<String>,
    /// `--max-fps`; `None` keeps the device rate.
    pub max_fps: Option<u32>,
    /// `--new-display=WxH`: mirror a new virtual display instead of the main
    /// one. Requires Android 12+; `None` keeps the physical display.
    pub new_display: Option<(u32, u32)>,
    /// `--video-codec`; the default is only passed when changed.
    pub video_codec: VideoCodec,
    /// `--no-audio` when false. Audio forwarding is on by default.
    pub audio: bool,
    /// `--no-control` when false. Control is on by default.
    pub control: bool,
    /// `-S, --turn-screen-off`.
    pub turn_screen_off: bool,
    /// `-w, --stay-awake`.
    pub stay_awake: bool,
    /// `--always-on-top`.
    pub always_on_top: bool,
    /// `-f, --fullscreen`.
    pub fullscreen: bool,
    /// `--window-borderless` (removes the title bar and window borders).
    pub window_borderless: bool,
    /// `-t, --show-touches`.
    pub show_touches: bool,
    /// `--power-off-on-close`.
    pub power_off_on_close: bool,
    /// `--window-title`; empty is treated as unset.
    pub window_title: Option<String>,
    /// `--audio-source`; `None` keeps scrcpy's `output`.
    pub audio_source: Option<String>,
    /// `--audio-codec`; `None` keeps scrcpy's `opus`.
    pub audio_codec: Option<String>,
    /// `--audio-bit-rate`; `None` keeps scrcpy's default.
    pub audio_bit_rate: Option<String>,
    /// `--audio-dup` (only meaningful with `--audio-source=playback`).
    pub audio_dup: bool,
    /// `--video-source=camera` when true. Android 12+.
    pub camera: bool,
    /// `--camera-id`.
    pub camera_id: Option<String>,
    /// `--camera-facing` (front, back, external).
    pub camera_facing: Option<String>,
    /// `--camera-size=WxH`.
    pub camera_size: Option<String>,
    /// `--camera-fps`.
    pub camera_fps: Option<u32>,
    /// `--camera-zoom`.
    pub camera_zoom: Option<String>,
    /// `--camera-torch`.
    pub camera_torch: bool,
    /// `--camera-high-speed`.
    pub camera_high_speed: bool,
    /// `--keyboard` (disabled, sdk, uhid, aoa); `None` keeps the default.
    pub keyboard: Option<String>,
    /// `--mouse` (disabled, sdk, uhid, aoa); `None` keeps the default.
    pub mouse: Option<String>,
    /// `--gamepad` (disabled, uhid, aoa); `None` keeps the default.
    pub gamepad: Option<String>,
    /// `--otg` (mirroring disabled).
    pub otg: bool,
    /// `--keep-active`.
    pub keep_active: bool,
    /// `--disable-screensaver`.
    pub disable_screensaver: bool,
    /// `--no-power-on`.
    pub no_power_on: bool,
    /// `--record=file`.
    pub record: Option<String>,
    /// `--record-format`.
    pub record_format: Option<String>,
    /// `--time-limit` in seconds; `None`/0 keeps it unlimited.
    pub time_limit: Option<u32>,
    /// `--no-playback` (record only).
    pub no_playback: bool,
    /// `--window-x` (a number or empty for auto).
    pub window_x: Option<String>,
    /// `--window-y` (a number or empty for auto).
    pub window_y: Option<String>,
    /// `--window-width`; 0/None means automatic.
    pub window_width: Option<u32>,
    /// `--window-height`; 0/None means automatic.
    pub window_height: Option<u32>,
    /// `--no-window` (headless; implies no video playback).
    pub no_window: bool,
    /// `--background-color` (`#RGB` or `#RRGGBB`).
    pub background_color: Option<String>,
    /// `--render-fit` (letterbox, stretched, unscaled).
    pub render_fit: Option<String>,
    /// Extra tokens appended last, already split by [`split_raw_args`].
    pub raw_args: Vec<String>,
}

impl Default for ScrcpyOptions {
    fn default() -> Self {
        Self {
            max_size: None,
            video_bit_rate: None,
            max_fps: None,
            new_display: None,
            video_codec: VideoCodec::H264,
            audio: true,
            control: true,
            turn_screen_off: false,
            stay_awake: false,
            always_on_top: false,
            fullscreen: false,
            window_borderless: false,
            show_touches: false,
            power_off_on_close: false,
            window_title: None,
            audio_source: None,
            audio_codec: None,
            audio_bit_rate: None,
            audio_dup: false,
            camera: false,
            camera_id: None,
            camera_facing: None,
            camera_size: None,
            camera_fps: None,
            camera_zoom: None,
            camera_torch: false,
            camera_high_speed: false,
            keyboard: None,
            mouse: None,
            gamepad: None,
            otg: false,
            keep_active: false,
            disable_screensaver: false,
            no_power_on: false,
            record: None,
            record_format: None,
            time_limit: None,
            no_playback: false,
            window_x: None,
            window_y: None,
            window_width: None,
            window_height: None,
            no_window: false,
            background_color: None,
            render_fit: None,
            raw_args: Vec::new(),
        }
    }
}

impl ScrcpyOptions {
    /// Build the argument vector, in a stable order. `serial` is the selected
    /// device (`-s`), so a session can never fall back to another phone.
    pub fn to_args(&self, serial: Option<&str>) -> Vec<String> {
        let mut args = Vec::new();

        if let Some(serial) = serial {
            args.push("-s".to_owned());
            args.push(serial.to_owned());
        }

        if let Some(size) = self.max_size {
            args.push(format!("--max-size={size}"));
        }

        if let Some(rate) = self
            .video_bit_rate
            .as_deref()
            .map(str::trim)
            .filter(|rate| !rate.is_empty())
        {
            args.push(format!("--video-bit-rate={rate}"));
        }

        if let Some(fps) = self.max_fps {
            args.push(format!("--max-fps={fps}"));
        }

        if let Some((width, height)) = self.new_display {
            args.push(format!("--new-display={width}x{height}"));
        }

        if self.video_codec != VideoCodec::H264 {
            args.push(format!("--video-codec={}", self.video_codec.flag()));
        }

        if self.camera {
            args.push("--video-source=camera".to_owned());

            if let Some(value) = cleaned(&self.camera_id) {
                args.push(format!("--camera-id={value}"));
            }
            if let Some(value) = cleaned(&self.camera_facing) {
                args.push(format!("--camera-facing={value}"));
            }
            if let Some(value) = cleaned(&self.camera_size) {
                args.push(format!("--camera-size={value}"));
            }
            if let Some(fps) = self.camera_fps {
                args.push(format!("--camera-fps={fps}"));
            }
            if let Some(value) = cleaned(&self.camera_zoom) {
                args.push(format!("--camera-zoom={value}"));
            }
            if self.camera_torch {
                args.push("--camera-torch".to_owned());
            }
            if self.camera_high_speed {
                args.push("--camera-high-speed".to_owned());
            }
        }

        if !self.audio {
            args.push("--no-audio".to_owned());
        }

        if let Some(value) = cleaned(&self.audio_source) {
            args.push(format!("--audio-source={value}"));
        }
        if let Some(value) = cleaned(&self.audio_codec) {
            args.push(format!("--audio-codec={value}"));
        }
        if let Some(value) = cleaned(&self.audio_bit_rate) {
            args.push(format!("--audio-bit-rate={value}"));
        }
        if self.audio_dup {
            args.push("--audio-dup".to_owned());
        }

        if !self.control {
            args.push("--no-control".to_owned());
        }

        if let Some(value) = cleaned(&self.keyboard) {
            args.push(format!("--keyboard={value}"));
        }
        if let Some(value) = cleaned(&self.mouse) {
            args.push(format!("--mouse={value}"));
        }
        if let Some(value) = cleaned(&self.gamepad) {
            args.push(format!("--gamepad={value}"));
        }
        if self.otg {
            args.push("--otg".to_owned());
        }
        if self.keep_active {
            args.push("--keep-active".to_owned());
        }
        if self.disable_screensaver {
            args.push("--disable-screensaver".to_owned());
        }
        if self.no_power_on {
            args.push("--no-power-on".to_owned());
        }

        if let Some(value) = cleaned(&self.record) {
            args.push(format!("--record={value}"));
        }
        if let Some(value) = cleaned(&self.record_format) {
            args.push(format!("--record-format={value}"));
        }
        if let Some(seconds) = self.time_limit.filter(|seconds| *seconds > 0) {
            args.push(format!("--time-limit={seconds}"));
        }
        if self.no_playback {
            args.push("--no-playback".to_owned());
        }

        if self.turn_screen_off {
            args.push("--turn-screen-off".to_owned());
        }

        if self.stay_awake {
            args.push("--stay-awake".to_owned());
        }

        if self.always_on_top {
            args.push("--always-on-top".to_owned());
        }

        if self.fullscreen {
            args.push("--fullscreen".to_owned());
        }

        if self.window_borderless {
            args.push("--window-borderless".to_owned());
        }

        if self.show_touches {
            args.push("--show-touches".to_owned());
        }

        if self.power_off_on_close {
            args.push("--power-off-on-close".to_owned());
        }

        if let Some(title) = self
            .window_title
            .as_deref()
            .map(str::trim)
            .filter(|title| !title.is_empty())
        {
            args.push(format!("--window-title={title}"));
        }

        if let Some(value) = cleaned(&self.window_x) {
            args.push(format!("--window-x={value}"));
        }
        if let Some(value) = cleaned(&self.window_y) {
            args.push(format!("--window-y={value}"));
        }
        if let Some(width) = self.window_width.filter(|width| *width > 0) {
            args.push(format!("--window-width={width}"));
        }
        if let Some(height) = self.window_height.filter(|height| *height > 0) {
            args.push(format!("--window-height={height}"));
        }
        if self.no_window {
            args.push("--no-window".to_owned());
        }
        if let Some(value) = cleaned(&self.background_color) {
            args.push(format!("--background-color={value}"));
        }
        if let Some(value) = cleaned(&self.render_fit) {
            args.push(format!("--render-fit={value}"));
        }

        args.extend(self.raw_args.iter().cloned());

        args
    }

    /// Shell-quoted text for the command preview only. It is never executed;
    /// the actual session uses `to_args` with `Command::arg` (C3).
    pub fn preview(&self, program: &str, serial: Option<&str>) -> String {
        let mut parts = Vec::with_capacity(1 + self.to_args(serial).len());
        parts.push(quote(program));

        for arg in self.to_args(serial) {
            parts.push(quote(&arg));
        }

        parts.join(" ")
    }
}

fn cleaned(value: &Option<String>) -> Option<&str> {
    value
        .as_deref()
        .map(str::trim)
        .filter(|value| !value.is_empty())
}

/// Split the Advanced field like a POSIX shell line, without ever running a
/// shell. Whitespace separates; single quotes are literal; double quotes allow
/// `\"` and `\\`; a backslash outside quotes escapes the next character.
pub fn split_raw_args(input: &str) -> Result<Vec<String>, String> {
    let mut args = Vec::new();
    let mut current = String::new();
    let mut has_current = false;
    let mut chars = input.chars().peekable();
    let mut quote: Option<char> = None;

    while let Some(c) = chars.next() {
        match quote {
            Some('\'') => {
                if c == '\'' {
                    quote = None;
                } else {
                    current.push(c);
                }
            }
            Some('"') => {
                if c == '"' {
                    quote = None;
                } else if c == '\\' {
                    match chars.next() {
                        Some(next @ ('"' | '\\')) => current.push(next),
                        Some(next) => {
                            current.push('\\');
                            current.push(next);
                        }
                        None => current.push('\\'),
                    }
                } else {
                    current.push(c);
                }
            }
            None => match c {
                '\'' | '"' => {
                    quote = Some(c);
                    has_current = true;
                }
                '\\' => {
                    if let Some(next) = chars.next() {
                        current.push(next);
                        has_current = true;
                    }
                }
                c if c.is_whitespace() => {
                    if has_current {
                        args.push(std::mem::take(&mut current));
                        has_current = false;
                    }
                }
                c => {
                    current.push(c);
                    has_current = true;
                }
            },
            _ => unreachable!(),
        }
    }

    if let Some(quote) = quote {
        return Err(format!("unclosed {quote} quote"));
    }
    if has_current {
        args.push(current);
    }

    Ok(args)
}

pub fn join_raw_args(args: &[String]) -> String {
    args.iter()
        .map(|arg| quote(arg))
        .collect::<Vec<_>>()
        .join(" ")
}

/// Quote one argument for display. Safe characters stay bare; anything else
/// is single-quoted, with an embedded quote written as `'\''`.
fn quote(arg: &str) -> String {
    let safe = !arg.is_empty()
        && arg.chars().all(|c| {
            c.is_ascii_alphanumeric()
                || matches!(c, '-' | '_' | '.' | '=' | '/' | ':' | '+' | ',' | '@')
        });

    if safe {
        return arg.to_owned();
    }

    let mut quoted = String::with_capacity(arg.len() + 2);
    quoted.push('\'');
    for c in arg.chars() {
        if c == '\'' {
            quoted.push_str("'\\''");
        } else {
            quoted.push(c);
        }
    }
    quoted.push('\'');
    quoted
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn defaults_only_pin_the_serial() {
        let args = ScrcpyOptions::default().to_args(Some("ABC123DEF456"));
        assert_eq!(args, vec!["-s", "ABC123DEF456"]);
    }

    #[test]
    fn all_common_options_build_in_a_stable_order() {
        let options = ScrcpyOptions {
            max_size: Some(1024),
            video_bit_rate: Some("8M".to_owned()),
            max_fps: Some(60),
            new_display: Some((1280, 720)),
            video_codec: VideoCodec::H265,
            audio: false,
            control: false,
            turn_screen_off: true,
            stay_awake: true,
            always_on_top: true,
            fullscreen: true,
            window_borderless: true,
            show_touches: true,
            power_off_on_close: true,
            window_title: Some("My Phone".to_owned()),
            raw_args: vec!["--foo".to_owned(), "bar baz".to_owned()],
            ..ScrcpyOptions::default()
        };

        assert_eq!(
            options.to_args(Some("ABC123DEF456")),
            vec![
                "-s",
                "ABC123DEF456",
                "--max-size=1024",
                "--video-bit-rate=8M",
                "--max-fps=60",
                "--new-display=1280x720",
                "--video-codec=h265",
                "--no-audio",
                "--no-control",
                "--turn-screen-off",
                "--stay-awake",
                "--always-on-top",
                "--fullscreen",
                "--window-borderless",
                "--show-touches",
                "--power-off-on-close",
                "--window-title=My Phone",
                "--foo",
                "bar baz",
            ]
        );
    }

    #[test]
    fn the_default_codec_is_omitted_and_blank_values_are_ignored() {
        let options = ScrcpyOptions {
            video_bit_rate: Some("   ".to_owned()),
            window_title: Some(String::new()),
            ..ScrcpyOptions::default()
        };

        assert_eq!(options.to_args(None), Vec::<String>::new());
    }

    #[test]
    fn preview_quotes_only_what_needs_it() {
        let options = ScrcpyOptions {
            window_title: Some("Taoot's phone".to_owned()),
            ..ScrcpyOptions::default()
        };

        assert_eq!(
            options.preview("/app/extra/scrcpy", Some("ABC123DEF456")),
            "/app/extra/scrcpy -s ABC123DEF456 '--window-title=Taoot'\\''s phone'"
        );
    }

    #[test]
    fn splits_raw_arguments_without_a_shell() {
        assert_eq!(
            split_raw_args("--max-fps 60").unwrap(),
            vec!["--max-fps", "60"]
        );
        assert_eq!(
            split_raw_args("--window-title=\"My Phone\"").unwrap(),
            vec!["--window-title=My Phone"]
        );
        assert_eq!(split_raw_args("'a b' c\\ d").unwrap(), vec!["a b", "c d"]);
        assert_eq!(split_raw_args("").unwrap(), Vec::<String>::new());
        assert_eq!(split_raw_args("   ").unwrap(), Vec::<String>::new());
        assert!(split_raw_args("'oops").is_err());
        assert!(split_raw_args("\"oops").is_err());
    }

    #[test]
    fn builds_the_extended_option_groups() {
        let options = ScrcpyOptions {
            camera: true,
            camera_id: Some("0".to_owned()),
            camera_facing: Some("front".to_owned()),
            camera_size: Some("1280x720".to_owned()),
            camera_fps: Some(30),
            camera_zoom: Some("2".to_owned()),
            camera_torch: true,
            camera_high_speed: true,
            audio_source: Some("mic".to_owned()),
            audio_codec: Some("aac".to_owned()),
            audio_bit_rate: Some("128K".to_owned()),
            audio_dup: true,
            keyboard: Some("uhid".to_owned()),
            mouse: Some("uhid".to_owned()),
            gamepad: Some("uhid".to_owned()),
            otg: true,
            keep_active: true,
            disable_screensaver: true,
            no_power_on: true,
            record: Some("/tmp/out.mp4".to_owned()),
            record_format: Some("mkv".to_owned()),
            time_limit: Some(60),
            no_playback: true,
            window_x: Some("10".to_owned()),
            window_y: Some("20".to_owned()),
            window_width: Some(800),
            window_height: Some(600),
            no_window: true,
            background_color: Some("#222".to_owned()),
            render_fit: Some("stretched".to_owned()),
            ..ScrcpyOptions::default()
        };

        let expected: Vec<String> = vec![
            "-s",
            "S",
            "--video-source=camera",
            "--camera-id=0",
            "--camera-facing=front",
            "--camera-size=1280x720",
            "--camera-fps=30",
            "--camera-zoom=2",
            "--camera-torch",
            "--camera-high-speed",
            "--audio-source=mic",
            "--audio-codec=aac",
            "--audio-bit-rate=128K",
            "--audio-dup",
            "--keyboard=uhid",
            "--mouse=uhid",
            "--gamepad=uhid",
            "--otg",
            "--keep-active",
            "--disable-screensaver",
            "--no-power-on",
            "--record=/tmp/out.mp4",
            "--record-format=mkv",
            "--time-limit=60",
            "--no-playback",
            "--window-x=10",
            "--window-y=20",
            "--window-width=800",
            "--window-height=600",
            "--no-window",
            "--background-color=#222",
            "--render-fit=stretched",
        ]
        .into_iter()
        .map(str::to_owned)
        .collect();

        assert_eq!(options.to_args(Some("S")), expected);
    }
}
