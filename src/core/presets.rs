// SPDX-License-Identifier: GPL-3.0-or-later

//! Named option presets stored in a GKeyFile (CR-10).
//!
//! JSON would need `serde_json`, which is not in the offline Flatpak vendor,
//! so presets use glib's keyfile format. One file holds all presets; the group
//! name is the preset name and the keys mirror [`ScrcpyOptions`].

use std::path::PathBuf;

use glib::KeyFile;

use crate::config;
use crate::core::options::{ScrcpyOptions, VideoCodec, join_raw_args, split_raw_args};

#[derive(Clone, Debug, PartialEq)]
pub struct Preset {
    pub name: String,
    pub options: ScrcpyOptions,
}

pub fn list() -> Vec<Preset> {
    let keyfile = KeyFile::new();
    if keyfile
        .load_from_file(path(), glib::KeyFileFlags::NONE)
        .is_err()
    {
        return Vec::new();
    }

    keyfile
        .groups()
        .iter()
        .map(|group| Preset {
            name: group.to_string(),
            options: read(&keyfile, group),
        })
        .collect()
}

pub fn save(preset: &Preset) -> Result<(), String> {
    let name = preset.name.trim();
    if !valid_name(name) {
        return Err("Preset names cannot be empty or contain [ ] or a newline".to_owned());
    }

    let path = path();
    if let Some(parent) = path.parent() {
        std::fs::create_dir_all(parent).map_err(|err| format!("{}: {err}", parent.display()))?;
    }

    let keyfile = KeyFile::new();
    let _ = keyfile.load_from_file(&path, glib::KeyFileFlags::NONE);
    if keyfile.has_group(name) {
        let _ = keyfile.remove_group(name);
    }
    write(&keyfile, name, &preset.options);

    keyfile
        .save_to_file(&path)
        .map_err(|err| format!("{}: {err}", path.display()))
}

pub fn remove(name: &str) -> Result<(), String> {
    let path = path();
    let keyfile = KeyFile::new();
    if keyfile
        .load_from_file(&path, glib::KeyFileFlags::NONE)
        .is_err()
    {
        return Ok(());
    }

    if !keyfile.has_group(name) {
        return Ok(());
    }
    let _ = keyfile.remove_group(name);

    keyfile
        .save_to_file(&path)
        .map_err(|err| format!("{}: {err}", path.display()))
}

fn path() -> PathBuf {
    glib::user_config_dir()
        .join(config::APP_ID)
        .join("presets.ini")
}

fn valid_name(name: &str) -> bool {
    !name.is_empty() && !name.chars().any(|c| matches!(c, '[' | ']' | '\n' | '\r'))
}

fn write(keyfile: &KeyFile, group: &str, options: &ScrcpyOptions) {
    put_u32(keyfile, group, "max_size", options.max_size);
    put_str(
        keyfile,
        group,
        "video_bit_rate",
        options.video_bit_rate.as_deref(),
    );
    put_u32(keyfile, group, "max_fps", options.max_fps);
    if let Some((width, height)) = options.new_display {
        keyfile.set_string(group, "new_display", &format!("{width}x{height}"));
    }
    keyfile.set_string(group, "video_codec", options.video_codec.flag());

    keyfile.set_boolean(group, "audio", options.audio);
    keyfile.set_boolean(group, "control", options.control);
    keyfile.set_boolean(group, "turn_screen_off", options.turn_screen_off);
    keyfile.set_boolean(group, "stay_awake", options.stay_awake);
    keyfile.set_boolean(group, "always_on_top", options.always_on_top);
    keyfile.set_boolean(group, "fullscreen", options.fullscreen);
    keyfile.set_boolean(group, "window_borderless", options.window_borderless);
    keyfile.set_boolean(group, "show_touches", options.show_touches);
    keyfile.set_boolean(group, "power_off_on_close", options.power_off_on_close);
    put_str(
        keyfile,
        group,
        "window_title",
        options.window_title.as_deref(),
    );

    put_str(
        keyfile,
        group,
        "audio_source",
        options.audio_source.as_deref(),
    );
    put_str(
        keyfile,
        group,
        "audio_codec",
        options.audio_codec.as_deref(),
    );
    put_str(
        keyfile,
        group,
        "audio_bit_rate",
        options.audio_bit_rate.as_deref(),
    );
    keyfile.set_boolean(group, "audio_dup", options.audio_dup);

    keyfile.set_boolean(group, "camera", options.camera);
    put_str(keyfile, group, "camera_id", options.camera_id.as_deref());
    put_str(
        keyfile,
        group,
        "camera_facing",
        options.camera_facing.as_deref(),
    );
    put_str(
        keyfile,
        group,
        "camera_size",
        options.camera_size.as_deref(),
    );
    put_u32(keyfile, group, "camera_fps", options.camera_fps);
    put_str(
        keyfile,
        group,
        "camera_zoom",
        options.camera_zoom.as_deref(),
    );
    keyfile.set_boolean(group, "camera_torch", options.camera_torch);
    keyfile.set_boolean(group, "camera_high_speed", options.camera_high_speed);

    put_str(keyfile, group, "keyboard", options.keyboard.as_deref());
    put_str(keyfile, group, "mouse", options.mouse.as_deref());
    put_str(keyfile, group, "gamepad", options.gamepad.as_deref());
    keyfile.set_boolean(group, "otg", options.otg);
    keyfile.set_boolean(group, "keep_active", options.keep_active);
    keyfile.set_boolean(group, "disable_screensaver", options.disable_screensaver);
    keyfile.set_boolean(group, "no_power_on", options.no_power_on);

    put_str(keyfile, group, "record", options.record.as_deref());
    put_str(
        keyfile,
        group,
        "record_format",
        options.record_format.as_deref(),
    );
    put_u32(keyfile, group, "time_limit", options.time_limit);
    keyfile.set_boolean(group, "no_playback", options.no_playback);

    put_str(keyfile, group, "window_x", options.window_x.as_deref());
    put_str(keyfile, group, "window_y", options.window_y.as_deref());
    put_u32(keyfile, group, "window_width", options.window_width);
    put_u32(keyfile, group, "window_height", options.window_height);
    keyfile.set_boolean(group, "no_window", options.no_window);
    put_str(
        keyfile,
        group,
        "background_color",
        options.background_color.as_deref(),
    );
    put_str(keyfile, group, "render_fit", options.render_fit.as_deref());

    let raw = join_raw_args(&options.raw_args);
    if !raw.is_empty() {
        keyfile.set_string(group, "raw_args", &raw);
    }
}

fn read(keyfile: &KeyFile, group: &str) -> ScrcpyOptions {
    ScrcpyOptions {
        max_size: get_u32(keyfile, group, "max_size"),
        video_bit_rate: get_str(keyfile, group, "video_bit_rate"),
        max_fps: get_u32(keyfile, group, "max_fps"),
        new_display: get_str(keyfile, group, "new_display").and_then(|value| {
            let (width, height) = value.split_once('x')?;
            Some((width.parse().ok()?, height.parse().ok()?))
        }),
        video_codec: get_str(keyfile, group, "video_codec")
            .and_then(|value| VideoCodec::from_flag(&value))
            .unwrap_or_default(),
        audio: get_bool(keyfile, group, "audio", true),
        control: get_bool(keyfile, group, "control", true),
        turn_screen_off: get_bool(keyfile, group, "turn_screen_off", false),
        stay_awake: get_bool(keyfile, group, "stay_awake", false),
        always_on_top: get_bool(keyfile, group, "always_on_top", false),
        fullscreen: get_bool(keyfile, group, "fullscreen", false),
        window_borderless: get_bool(keyfile, group, "window_borderless", false),
        show_touches: get_bool(keyfile, group, "show_touches", false),
        power_off_on_close: get_bool(keyfile, group, "power_off_on_close", false),
        window_title: get_str(keyfile, group, "window_title"),
        audio_source: get_str(keyfile, group, "audio_source"),
        audio_codec: get_str(keyfile, group, "audio_codec"),
        audio_bit_rate: get_str(keyfile, group, "audio_bit_rate"),
        audio_dup: get_bool(keyfile, group, "audio_dup", false),
        camera: get_bool(keyfile, group, "camera", false),
        camera_id: get_str(keyfile, group, "camera_id"),
        camera_facing: get_str(keyfile, group, "camera_facing"),
        camera_size: get_str(keyfile, group, "camera_size"),
        camera_fps: get_u32(keyfile, group, "camera_fps"),
        camera_zoom: get_str(keyfile, group, "camera_zoom"),
        camera_torch: get_bool(keyfile, group, "camera_torch", false),
        camera_high_speed: get_bool(keyfile, group, "camera_high_speed", false),
        keyboard: get_str(keyfile, group, "keyboard"),
        mouse: get_str(keyfile, group, "mouse"),
        gamepad: get_str(keyfile, group, "gamepad"),
        otg: get_bool(keyfile, group, "otg", false),
        keep_active: get_bool(keyfile, group, "keep_active", false),
        disable_screensaver: get_bool(keyfile, group, "disable_screensaver", false),
        no_power_on: get_bool(keyfile, group, "no_power_on", false),
        record: get_str(keyfile, group, "record"),
        record_format: get_str(keyfile, group, "record_format"),
        time_limit: get_u32(keyfile, group, "time_limit"),
        no_playback: get_bool(keyfile, group, "no_playback", false),
        window_x: get_str(keyfile, group, "window_x"),
        window_y: get_str(keyfile, group, "window_y"),
        window_width: get_u32(keyfile, group, "window_width"),
        window_height: get_u32(keyfile, group, "window_height"),
        no_window: get_bool(keyfile, group, "no_window", false),
        background_color: get_str(keyfile, group, "background_color"),
        render_fit: get_str(keyfile, group, "render_fit"),
        raw_args: get_str(keyfile, group, "raw_args")
            .map(|value| split_raw_args(&value).unwrap_or_default())
            .unwrap_or_default(),
    }
}

fn put_str(keyfile: &KeyFile, group: &str, key: &str, value: Option<&str>) {
    if let Some(value) = value.map(str::trim).filter(|value| !value.is_empty()) {
        keyfile.set_string(group, key, value);
    }
}

fn put_u32(keyfile: &KeyFile, group: &str, key: &str, value: Option<u32>) {
    if let Some(value) = value {
        keyfile.set_integer(group, key, value as i32);
    }
}

fn get_str(keyfile: &KeyFile, group: &str, key: &str) -> Option<String> {
    keyfile
        .string(group, key)
        .ok()
        .map(|value| value.to_string())
        .filter(|value| !value.is_empty())
}

fn get_u32(keyfile: &KeyFile, group: &str, key: &str) -> Option<u32> {
    keyfile
        .integer(group, key)
        .ok()
        .and_then(|value| u32::try_from(value).ok())
}

fn get_bool(keyfile: &KeyFile, group: &str, key: &str, default: bool) -> bool {
    keyfile.boolean(group, key).unwrap_or(default)
}

#[cfg(test)]
mod tests {
    use super::*;

    fn full_options() -> ScrcpyOptions {
        ScrcpyOptions {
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
            window_title: Some("Preset phone".to_owned()),
            audio_source: Some("mic".to_owned()),
            audio_codec: Some("aac".to_owned()),
            audio_bit_rate: Some("128K".to_owned()),
            audio_dup: true,
            camera: true,
            camera_id: Some("0".to_owned()),
            camera_facing: Some("front".to_owned()),
            camera_size: Some("1280x720".to_owned()),
            camera_fps: Some(30),
            camera_zoom: Some("2".to_owned()),
            camera_torch: true,
            camera_high_speed: true,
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
            raw_args: vec!["--foo".to_owned(), "bar baz".to_owned()],
        }
    }

    #[test]
    fn keyfile_round_trip_keeps_every_option() {
        let options = full_options();
        let keyfile = KeyFile::new();
        write(&keyfile, "Work", &options);

        assert_eq!(read(&keyfile, "Work"), options);
    }

    #[test]
    fn missing_keys_fall_back_to_defaults() {
        let keyfile = KeyFile::new();
        keyfile.set_string("Empty", "video_codec", "vp9");

        let options = read(&keyfile, "Empty");
        assert_eq!(options.video_codec, VideoCodec::Vp9);
        assert!(options.audio);
        assert!(options.control);
        assert_eq!(options.max_size, None);
        assert!(options.raw_args.is_empty());
    }

    #[test]
    fn rejects_unsafe_group_names() {
        assert!(valid_name("Work"));
        assert!(valid_name("Phone preset"));
        assert!(!valid_name(""));
        assert!(!valid_name("a[b"));
    }
}
