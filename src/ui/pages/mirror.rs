// SPDX-License-Identifier: GPL-3.0-or-later

//! Mirror launcher (DESIGN S3, M4).
//!
//! The page owns the common option widgets and calls the pure
//! [`ScrcpyOptions::to_args`] builder. The session, not the UI, spawns scrcpy;
//! output is pumped by the window into the Logs page.

use std::cell::{Cell, RefCell};
use std::rc::Rc;

use adw::prelude::*;
use gettextrs::gettext;

use crate::core::adb::{Device, DeviceState};
use crate::core::device_info::DeviceInfo;
use crate::core::options::{ScrcpyOptions, VideoCodec, join_raw_args, split_raw_args};
use crate::core::presets::{self, Preset};
use crate::core::session::Session;
use crate::core::toolchain::Toolchain;
use crate::ui::pages::logs::LogsPage;

const AUDIO_SOURCES: [&str; 11] = [
    "output",
    "playback",
    "mic",
    "mic-unprocessed",
    "mic-camcorder",
    "mic-voice-recognition",
    "mic-voice-communication",
    "voice-call",
    "voice-call-uplink",
    "voice-call-downlink",
    "voice-performance",
];
const AUDIO_CODECS: [&str; 4] = ["opus", "aac", "flac", "raw"];
const CAMERA_FACINGS: [&str; 3] = ["back", "front", "external"];
const KEYBOARD_MODES: [&str; 4] = ["sdk", "uhid", "aoa", "disabled"];
const MOUSE_MODES: [&str; 4] = ["sdk", "uhid", "aoa", "disabled"];
const GAMEPAD_MODES: [&str; 3] = ["uhid", "aoa", "disabled"];
const RECORD_FORMATS: [&str; 8] = ["mp4", "mkv", "m4a", "mka", "opus", "aac", "flac", "wav"];
const RENDER_FITS: [&str; 3] = ["letterbox", "stretched", "unscaled"];

#[derive(Clone)]
pub struct MirrorPage {
    root: adw::PreferencesPage,
    mirroring: gtk::Button,
    running: Rc<Cell<bool>>,
    on_status: Rc<dyn Fn(String)>,
    max_size: adw::SpinRow,
    output: adw::ActionRow,
    bit_rate: adw::EntryRow,
    max_fps: adw::SpinRow,
    codec: adw::ComboRow,
    virtual_display: adw::SwitchRow,
    virtual_width: adw::SpinRow,
    virtual_height: adw::SpinRow,
    audio: adw::SwitchRow,
    control: adw::SwitchRow,
    screen_off: adw::SwitchRow,
    stay_awake: adw::SwitchRow,
    show_touches: adw::SwitchRow,
    always_on_top: adw::SwitchRow,
    fullscreen: adw::SwitchRow,
    borderless: adw::SwitchRow,
    power_off: adw::SwitchRow,
    window_title: adw::EntryRow,
    raw: adw::EntryRow,
    audio_source: adw::ComboRow,
    audio_codec: adw::ComboRow,
    audio_bit_rate: adw::EntryRow,
    audio_dup: adw::SwitchRow,
    camera: adw::SwitchRow,
    camera_id: adw::EntryRow,
    camera_facing: adw::ComboRow,
    camera_size: adw::EntryRow,
    camera_fps: adw::SpinRow,
    camera_zoom: adw::EntryRow,
    camera_torch: adw::SwitchRow,
    camera_high_speed: adw::SwitchRow,
    keyboard: adw::ComboRow,
    mouse: adw::ComboRow,
    gamepad: adw::ComboRow,
    otg: adw::SwitchRow,
    keep_active: adw::SwitchRow,
    disable_screensaver: adw::SwitchRow,
    no_power_on: adw::SwitchRow,
    record: adw::EntryRow,
    record_format: adw::ComboRow,
    time_limit: adw::SpinRow,
    no_playback: adw::SwitchRow,
    window_x: adw::EntryRow,
    window_y: adw::EntryRow,
    window_width: adw::SpinRow,
    window_height: adw::SpinRow,
    no_window: adw::SwitchRow,
    background_color: adw::EntryRow,
    render_fit: adw::ComboRow,
    presets_dropdown: gtk::DropDown,
    presets: Rc<RefCell<Vec<Preset>>>,
    option_groups: Vec<adw::PreferencesGroup>,
    device: Rc<RefCell<Option<Device>>>,
    info: Rc<RefCell<Option<DeviceInfo>>>,
    toolchain: Option<Toolchain>,
    session: Session,
    logs: LogsPage,
}

impl MirrorPage {
    pub fn new(
        device: Rc<RefCell<Option<Device>>>,
        info: Rc<RefCell<Option<DeviceInfo>>>,
        toolchain: Option<Toolchain>,
        session: Session,
        logs: LogsPage,
        on_status: Rc<dyn Fn(String)>,
    ) -> Self {
        let root = adw::PreferencesPage::new();

        // CR-44: the Mirror page has no separate Mirroring card; one button
        // in the content header starts mirroring and becomes Stop while the
        // session runs. Feedback goes to a toast instead of a status card.
        let mirroring = gtk::Button::with_label(&gettext("Mirroring"));
        mirroring.add_css_class("suggested-action");
        mirroring.set_valign(gtk::Align::Center);
        mirroring.set_tooltip_text(Some(&gettext("Start mirroring")));

        let initial_preset = gettext("No presets");
        let presets_dropdown = gtk::DropDown::from_strings(&[initial_preset.as_str()]);
        presets_dropdown.set_hexpand(true);
        let load_preset = gtk::Button::with_label(&gettext("Load"));
        let delete_preset = gtk::Button::with_label(&gettext("Delete"));
        let save_preset = gtk::Button::with_label(&gettext("Save"));
        save_preset.add_css_class("suggested-action");

        let preset_controls = gtk::Box::new(gtk::Orientation::Horizontal, 6);
        preset_controls.set_margin_top(6);
        preset_controls.set_margin_bottom(6);
        preset_controls.set_margin_start(6);
        preset_controls.set_margin_end(6);
        preset_controls.append(&presets_dropdown);
        preset_controls.append(&load_preset);
        preset_controls.append(&delete_preset);
        preset_controls.append(&save_preset);

        let presets_group = adw::PreferencesGroup::builder()
            .title(gettext("Presets"))
            .build();
        presets_group.add(&preset_controls);
        presets_group.add(&hint(&gettext(
            "Save the current options under a name; Load applies them.",
        )));
        root.add(&presets_group);

        let max_size = adw::SpinRow::with_range(0.0, 7680.0, 1.0);
        max_size.set_title(&gettext("Max size (longest side, px)"));
        max_size.set_tooltip_text(Some(&gettext(
            "scrcpy keeps the aspect ratio; the output resolution below shows the result",
        )));

        let output = adw::ActionRow::builder()
            .title(gettext("Output resolution"))
            .subtitle(gettext("Native size"))
            .build();

        let bit_rate = adw::EntryRow::builder().title(gettext("Bit rate")).build();
        bit_rate.set_tooltip_text(Some(&gettext(
            "For example 8M; empty uses scrcpy's default",
        )));

        let max_fps = adw::SpinRow::with_range(0.0, 240.0, 1.0);
        max_fps.set_title(&gettext("Max frame rate"));
        max_fps.set_tooltip_text(Some(&gettext("Frames per second; 0 keeps the device rate")));

        let codecs = gtk::StringList::new(&["h264", "h265", "av1", "vp8", "vp9"]);
        let codec = adw::ComboRow::builder()
            .title(gettext("Video codec"))
            .model(&codecs)
            .selected(0)
            .build();

        let video = adw::PreferencesGroup::builder()
            .title(gettext("Video"))
            .build();
        video.add(&max_size);
        video.add(&output);
        video.add(&bit_rate);
        video.add(&max_fps);
        video.add(&codec);
        root.add(&video);

        let virtual_display = adw::SwitchRow::builder()
            .title(gettext("Use a virtual display"))
            .build();
        virtual_display.set_tooltip_text(Some(&gettext(
            "Requires Android 12+. Mirrors a new display, not the phone's physical screen.",
        )));

        let virtual_width = adw::SpinRow::with_range(320.0, 7680.0, 1.0);
        virtual_width.set_title(&gettext("Width (px)"));
        virtual_width.set_value(1280.0);
        virtual_width.set_sensitive(false);

        let virtual_height = adw::SpinRow::with_range(320.0, 7680.0, 1.0);
        virtual_height.set_title(&gettext("Height (px)"));
        virtual_height.set_value(720.0);
        virtual_height.set_sensitive(false);

        let virtual_group = adw::PreferencesGroup::builder()
            .title(gettext("Virtual display"))
            .build();
        virtual_group.add(&virtual_display);
        virtual_group.add(&virtual_width);
        virtual_group.add(&virtual_height);
        root.add(&virtual_group);

        let camera = switch_row(&gettext("Mirror the camera"));
        camera.set_tooltip_text(Some(&gettext(
            "Android 12+. Uses --video-source=camera instead of the screen.",
        )));
        let camera_id = entry(&gettext("Camera id"));
        camera_id.set_tooltip_text(Some(&gettext("Empty uses scrcpy's default camera")));
        let camera_facing = combo(
            &gettext("Camera facing"),
            &["Default", "back", "front", "external"],
        );
        let camera_size = entry(&gettext("Camera size (WxH)"));
        let camera_size_hint = hint(&gettext("For example 1280x720; empty uses the sensor size"));
        let camera_fps = spin(&gettext("Camera FPS"), 240.0);
        let camera_zoom = entry(&gettext("Camera zoom"));
        let camera_torch = switch_row(&gettext("Camera torch"));
        let camera_high_speed = switch_row(&gettext("High-speed camera mode"));

        camera_id.set_sensitive(false);
        camera_facing.set_sensitive(false);
        camera_size.set_sensitive(false);
        camera_fps.set_sensitive(false);
        camera_zoom.set_sensitive(false);
        camera_torch.set_sensitive(false);
        camera_high_speed.set_sensitive(false);

        let camera_group = adw::PreferencesGroup::builder()
            .title(gettext("Camera"))
            .build();
        camera_group.add(&camera);
        camera_group.add(&camera_id);
        camera_group.add(&camera_facing);
        camera_group.add(&camera_size);
        camera_group.add(&camera_size_hint);
        camera_group.add(&camera_fps);
        camera_group.add(&camera_zoom);
        camera_group.add(&camera_torch);
        camera_group.add(&camera_high_speed);
        root.add(&camera_group);

        let audio = adw::SwitchRow::builder()
            .title(gettext("Forward audio"))
            .active(true)
            .build();

        let audio_group = adw::PreferencesGroup::builder()
            .title(gettext("Audio"))
            .build();
        audio_group.add(&audio);

        let audio_source = combo(
            &gettext("Audio source"),
            &[
                "Default",
                "output",
                "playback",
                "mic",
                "mic-unprocessed",
                "mic-camcorder",
                "mic-voice-recognition",
                "mic-voice-communication",
                "voice-call",
                "voice-call-uplink",
                "voice-call-downlink",
                "voice-performance",
            ],
        );
        let audio_codec = combo(
            &gettext("Audio codec"),
            &["Default", "opus", "aac", "flac", "raw"],
        );
        let audio_bit_rate = entry(&gettext("Audio bit rate"));
        audio_bit_rate.set_tooltip_text(Some(&gettext(
            "For example 128K; empty uses scrcpy's default",
        )));
        let audio_dup = switch_row(&gettext("Duplicate audio (keep playing on the device)"));
        audio_dup.set_tooltip_text(Some(&gettext("Only with Audio source = playback")));
        audio_group.add(&audio_source);
        audio_group.add(&audio_codec);
        audio_group.add(&audio_bit_rate);
        audio_group.add(&audio_dup);
        root.add(&audio_group);

        let control = adw::SwitchRow::builder()
            .title(gettext("Control the device"))
            .active(true)
            .build();
        let screen_off = adw::SwitchRow::builder()
            .title(gettext("Turn the screen off when mirroring starts"))
            .build();
        let stay_awake = adw::SwitchRow::builder()
            .title(gettext("Keep the device awake"))
            .build();
        let show_touches = adw::SwitchRow::builder()
            .title(gettext("Show touches"))
            .build();
        let keyboard = combo(
            &gettext("Keyboard mode"),
            &["Default", "sdk", "uhid", "aoa", "disabled"],
        );
        let mouse = combo(
            &gettext("Mouse mode"),
            &["Default", "sdk", "uhid", "aoa", "disabled"],
        );
        let gamepad = combo(
            &gettext("Gamepad mode"),
            &["Default", "uhid", "aoa", "disabled"],
        );
        let otg = switch_row(&gettext("OTG mode (no mirroring)"));
        otg.set_tooltip_text(Some(&gettext(
            "Simulates a physical keyboard/mouse over OTG; mirroring is disabled.",
        )));
        let keep_active = switch_row(&gettext("Keep active (simulate input)"));
        let disable_screensaver = switch_row(&gettext("Disable the screensaver"));
        let no_power_on = switch_row(&gettext("Do not power the device on"));

        let control_group = adw::PreferencesGroup::builder()
            .title(gettext("Device control"))
            .build();
        control_group.add(&control);
        control_group.add(&screen_off);
        control_group.add(&stay_awake);
        control_group.add(&show_touches);
        control_group.add(&keyboard);
        control_group.add(&mouse);
        control_group.add(&gamepad);
        root.add(&control_group);

        let record = entry(&gettext("Record to file"));
        record.set_tooltip_text(Some(&gettext(
            "Path inside the sandbox; the format comes from the extension or Record format",
        )));
        let record_format = combo(
            &gettext("Record format"),
            &[
                "Default", "mp4", "mkv", "m4a", "mka", "opus", "aac", "flac", "wav",
            ],
        );
        let time_limit = spin(&gettext("Time limit (seconds)"), 86_400.0);
        time_limit.set_tooltip_text(Some(&gettext("0 means unlimited")));
        let no_playback = switch_row(&gettext("Record only (no playback)"));

        let recording_group = adw::PreferencesGroup::builder()
            .title(gettext("Recording"))
            .build();
        recording_group.add(&record);
        recording_group.add(&record_format);
        recording_group.add(&time_limit);
        recording_group.add(&no_playback);
        root.add(&recording_group);

        let always_on_top = adw::SwitchRow::builder()
            .title(gettext("Always on top"))
            .build();
        let fullscreen = adw::SwitchRow::builder()
            .title(gettext("Fullscreen"))
            .build();
        let borderless = adw::SwitchRow::builder()
            .title(gettext("Hide the window title bar"))
            .build();
        borderless.set_tooltip_text(Some(&gettext(
            "Uses scrcpy --window-borderless, which also removes the window borders",
        )));
        let power_off = adw::SwitchRow::builder()
            .title(gettext("Turn the device screen off on close"))
            .build();
        let window_title = adw::EntryRow::builder()
            .title(gettext("Window title"))
            .build();
        window_title.set_tooltip_text(Some(&gettext("Empty keeps scrcpy's default")));
        let window_x = entry(&gettext("Window X"));
        window_x.set_tooltip_text(Some(&gettext("Empty means automatic")));
        let window_y = entry(&gettext("Window Y"));
        window_y.set_tooltip_text(Some(&gettext("Empty means automatic")));
        let window_width = spin(&gettext("Window width (px)"), 7680.0);
        window_width.set_tooltip_text(Some(&gettext("0 means automatic")));
        let window_height = spin(&gettext("Window height (px)"), 7680.0);
        window_height.set_tooltip_text(Some(&gettext("0 means automatic")));
        let no_window = switch_row(&gettext("No scrcpy window (headless)"));
        no_window.set_tooltip_text(Some(&gettext("Implies --no-video-playback")));
        let background_color = entry(&gettext("Background color"));
        background_color.set_tooltip_text(Some(&gettext("For example #222 or #222222")));
        let render_fit = combo(
            &gettext("Render fit"),
            &["Default", "letterbox", "stretched", "unscaled"],
        );

        let window_group = adw::PreferencesGroup::builder()
            .title(gettext("Window"))
            .build();
        window_group.add(&always_on_top);
        window_group.add(&fullscreen);
        window_group.add(&borderless);
        window_group.add(&power_off);
        window_group.add(&window_title);
        root.add(&window_group);

        let raw = adw::EntryRow::builder()
            .title(gettext("Additional arguments"))
            .build();
        raw.set_tooltip_text(Some(&gettext(
            "Split like a shell line; passed last, never through a shell",
        )));

        let raw_hint = gtk::Label::builder()
            .label(gettext(
                "Example: --max-fps 60 --no-audio. Quotes group spaces.",
            ))
            .xalign(0.0)
            .wrap(true)
            .margin_top(6)
            .margin_bottom(6)
            .margin_start(12)
            .margin_end(12)
            .build();
        raw_hint.add_css_class("dim-label");

        let advanced_group = adw::PreferencesGroup::builder()
            .title(gettext("Advanced"))
            .build();
        advanced_group.add(&otg);
        advanced_group.add(&keep_active);
        advanced_group.add(&disable_screensaver);
        advanced_group.add(&no_power_on);
        advanced_group.add(&window_x);
        advanced_group.add(&window_y);
        advanced_group.add(&window_width);
        advanced_group.add(&window_height);
        advanced_group.add(&no_window);
        advanced_group.add(&background_color);
        advanced_group.add(&render_fit);
        advanced_group.add(&raw);
        advanced_group.add(&raw_hint);
        root.add(&advanced_group);

        let page = Self {
            root,
            mirroring,
            running: Rc::new(Cell::new(false)),
            on_status,
            max_size,
            output,
            bit_rate,
            max_fps,
            codec,
            virtual_display,
            virtual_width,
            virtual_height,
            audio,
            control,
            screen_off,
            stay_awake,
            show_touches,
            always_on_top,
            fullscreen,
            borderless,
            power_off,
            window_title,
            raw,
            audio_source,
            audio_codec,
            audio_bit_rate,
            audio_dup,
            camera,
            camera_id,
            camera_facing,
            camera_size,
            camera_fps,
            camera_zoom,
            camera_torch,
            camera_high_speed,
            keyboard,
            mouse,
            gamepad,
            otg,
            keep_active,
            disable_screensaver,
            no_power_on,
            record,
            record_format,
            time_limit,
            no_playback,
            window_x,
            window_y,
            window_width,
            window_height,
            no_window,
            background_color,
            render_fit,
            presets_dropdown,
            presets: Rc::new(RefCell::new(Vec::new())),
            option_groups: vec![
                video,
                virtual_group,
                camera_group,
                audio_group,
                control_group,
                recording_group,
                window_group,
                advanced_group,
            ],
            device,
            info,
            toolchain,
            session,
            logs,
        };

        let page_for_camera = page.clone();
        page.camera.connect_active_notify(move |row| {
            page_for_camera.set_camera_sensitive(row.is_active());
        });

        page.refresh_presets();

        let page_for_load = page.clone();
        load_preset.connect_clicked(move |_| page_for_load.load_selected_preset());

        let page_for_delete = page.clone();
        delete_preset.connect_clicked(move |_| page_for_delete.delete_selected_preset());

        let page_for_save = page.clone();
        save_preset.connect_clicked(move |_| page_for_save.save_preset_dialog());

        let refresh: Rc<dyn Fn()> = {
            let page = page.clone();
            Rc::new(move || page.refresh())
        };

        let r = Rc::clone(&refresh);
        page.max_size.connect_value_notify(move |_| r());
        let r = Rc::clone(&refresh);
        page.bit_rate.connect_changed(move |_| r());
        let r = Rc::clone(&refresh);
        page.max_fps.connect_value_notify(move |_| r());
        let r = Rc::clone(&refresh);
        page.codec.connect_selected_notify(move |_| r());
        let page_for_virtual = page.clone();
        let r = Rc::clone(&refresh);
        page.virtual_display.connect_active_notify(move |row| {
            page_for_virtual
                .virtual_width
                .set_sensitive(row.is_active());
            page_for_virtual
                .virtual_height
                .set_sensitive(row.is_active());
            r();
        });
        let r = Rc::clone(&refresh);
        page.virtual_width.connect_value_notify(move |_| r());
        let r = Rc::clone(&refresh);
        page.virtual_height.connect_value_notify(move |_| r());
        let r = Rc::clone(&refresh);
        page.audio.connect_active_notify(move |_| r());
        let r = Rc::clone(&refresh);
        page.control.connect_active_notify(move |_| r());
        let r = Rc::clone(&refresh);
        page.screen_off.connect_active_notify(move |_| r());
        let r = Rc::clone(&refresh);
        page.stay_awake.connect_active_notify(move |_| r());
        let r = Rc::clone(&refresh);
        page.show_touches.connect_active_notify(move |_| r());
        let r = Rc::clone(&refresh);
        page.always_on_top.connect_active_notify(move |_| r());
        let r = Rc::clone(&refresh);
        page.fullscreen.connect_active_notify(move |_| r());
        let r = Rc::clone(&refresh);
        page.borderless.connect_active_notify(move |_| r());
        let r = Rc::clone(&refresh);
        page.power_off.connect_active_notify(move |_| r());
        let r = Rc::clone(&refresh);
        page.window_title.connect_changed(move |_| r());

        let page_for_toggle = page.clone();
        page.mirroring
            .connect_clicked(move |_| page_for_toggle.toggle_session());

        page.refresh();
        page
    }

    pub fn widget(&self) -> &adw::PreferencesPage {
        &self.root
    }

    /// The header's Mirroring/Stop button (CR-44).
    pub fn mirroring_widget(&self) -> &gtk::Button {
        &self.mirroring
    }

    pub fn set_running(&self, running: bool) {
        self.running.set(running);
        for group in &self.option_groups {
            group.set_sensitive(!running);
        }
        self.update_mirroring_button();
    }

    /// Keep the single header button truthful: start while idle (disabled
    /// without a ready phone) and Stop while a session runs.
    fn update_mirroring_button(&self) {
        let running = self.running.get() || self.session.is_running();
        let (label, tooltip) = if running {
            (gettext("Stop"), gettext("Stop mirroring"))
        } else {
            (gettext("Mirroring"), gettext("Start mirroring"))
        };
        self.mirroring.set_label(&label);
        self.mirroring.set_tooltip_text(Some(&tooltip));
        self.mirroring.set_sensitive(running || self.is_ready());
    }

    pub fn set_status(&self, text: &str) {
        (self.on_status)(text.to_owned());
    }

    /// Refresh the button state after the selected device changed.
    pub fn refresh(&self) {
        self.update_mirroring_button();
        self.update_output();
    }

    fn is_ready(&self) -> bool {
        self.device
            .borrow()
            .as_ref()
            .is_some_and(|device| device.state == DeviceState::Ready)
    }

    /// Make the explicit result of `--max-size` / `--new-display` visible, so
    /// "max size" is not just an abstract number.
    fn update_output(&self) {
        let virtual_size = self.virtual_display.is_active().then(|| {
            (
                self.virtual_width.value() as u32,
                self.virtual_height.value() as u32,
            )
        });
        let native = self.info.borrow().as_ref().and_then(|info| info.resolution);
        let source = virtual_size.or(native);
        let max = self.max_size.value() as u32;

        let text = match source {
            Some((width, height)) => {
                let (out_width, out_height) = scale_to_max(width, height, max);
                let scaled = out_width != width || out_height != height;
                match (virtual_size.is_some(), scaled) {
                    (true, true) => format!(
                        "≈ {out_width} × {out_height} px (virtual display {width} × {height})"
                    ),
                    (true, false) => format!("{width} × {height} px (virtual display)"),
                    (false, true) => {
                        format!("≈ {out_width} × {out_height} px (from {width} × {height})")
                    }
                    (false, false) => format!("{width} × {height} px (native)"),
                }
            }
            None => gettext("Unknown until the device details load"),
        };

        self.output.set_subtitle(&text);
    }

    fn refresh_presets(&self) {
        let presets = presets::list();
        let mut names: Vec<String> = presets.iter().map(|preset| preset.name.clone()).collect();
        if names.is_empty() {
            names.push(gettext("No presets"));
        }
        let refs: Vec<&str> = names.iter().map(String::as_str).collect();
        let model = gtk::StringList::new(&refs);
        self.presets_dropdown.set_model(Some(&model));
        self.presets_dropdown.set_selected(0);
        *self.presets.borrow_mut() = presets;
    }

    fn selected_preset(&self) -> Option<Preset> {
        let index = self.presets_dropdown.selected() as usize;
        self.presets.borrow().get(index).cloned()
    }

    fn load_selected_preset(&self) {
        let Some(preset) = self.selected_preset() else {
            return;
        };
        self.apply_options(&preset.options);
        self.set_status(&format!("Loaded preset {}", preset.name));
    }

    fn delete_selected_preset(&self) {
        let Some(preset) = self.selected_preset() else {
            return;
        };
        match presets::remove(&preset.name) {
            Ok(()) => {
                self.refresh_presets();
                self.set_status(&format!("Deleted preset {}", preset.name));
            }
            Err(err) => self.set_status(&err),
        }
    }

    fn save_preset_dialog(&self) {
        let dialog = adw::Dialog::builder()
            .title(gettext("Save preset"))
            .content_width(360)
            .build();

        let header = adw::HeaderBar::new();
        let cancel = gtk::Button::with_label(&gettext("Cancel"));
        let save = gtk::Button::with_label(&gettext("Save"));
        save.add_css_class("suggested-action");
        header.pack_start(&cancel);
        header.pack_end(&save);
        header.set_title_widget(Some(&adw::WindowTitle::new(&gettext("Save preset"), "")));

        let name = adw::EntryRow::builder()
            .title(gettext("Preset name"))
            .build();
        if let Some(preset) = self.selected_preset() {
            name.set_text(&preset.name);
        }

        let page = adw::PreferencesPage::new();
        let group = adw::PreferencesGroup::new();
        group.add(&name);
        page.add(&group);

        let toolbar = adw::ToolbarView::new();
        toolbar.add_top_bar(&header);
        toolbar.set_content(Some(&page));
        dialog.set_child(Some(&toolbar));

        let dialog_for_cancel = dialog.clone();
        cancel.connect_clicked(move |_| {
            dialog_for_cancel.close();
        });

        let page_for_save = self.clone();
        let dialog_for_save = dialog.clone();
        let name_for_save = name.clone();
        save.connect_clicked(move |_| {
            page_for_save.save_preset(&name_for_save.text(), &dialog_for_save);
        });

        dialog.present(Some(&self.root));
    }

    fn save_preset(&self, name: &str, dialog: &adw::Dialog) {
        let name = name.trim();
        if name.is_empty() {
            self.set_status(&gettext("Preset name cannot be empty"));
            return;
        }

        let raw = match split_raw_args(&self.raw.text()) {
            Ok(args) => args,
            Err(err) => {
                self.set_status(&format!("Raw arguments: {err}"));
                return;
            }
        };

        let mut options = self.read_options();
        options.raw_args = raw;

        match presets::save(&Preset {
            name: name.to_owned(),
            options,
        }) {
            Ok(()) => {
                self.refresh_presets();
                self.set_status(&format!("Saved preset {name}"));
                dialog.close();
            }
            Err(err) => self.set_status(&err),
        }
    }

    /// Push a loaded preset back into every widget.
    fn apply_options(&self, options: &ScrcpyOptions) {
        self.max_size
            .set_value(options.max_size.unwrap_or(0) as f64);
        self.bit_rate
            .set_text(options.video_bit_rate.as_deref().unwrap_or(""));
        self.max_fps.set_value(options.max_fps.unwrap_or(0) as f64);
        self.codec
            .set_selected(video_codec_index(options.video_codec));

        let (virtual_width, virtual_height) = options.new_display.unwrap_or((1280, 720));
        self.virtual_display
            .set_active(options.new_display.is_some());
        self.virtual_width.set_value(virtual_width as f64);
        self.virtual_height.set_value(virtual_height as f64);

        self.audio.set_active(options.audio);
        self.audio_source
            .set_selected(combo_index(&AUDIO_SOURCES, &options.audio_source));
        self.audio_codec
            .set_selected(combo_index(&AUDIO_CODECS, &options.audio_codec));
        self.audio_bit_rate
            .set_text(options.audio_bit_rate.as_deref().unwrap_or(""));
        self.audio_dup.set_active(options.audio_dup);

        self.camera.set_active(options.camera);
        self.set_camera_sensitive(options.camera);
        self.camera_id
            .set_text(options.camera_id.as_deref().unwrap_or(""));
        self.camera_facing
            .set_selected(combo_index(&CAMERA_FACINGS, &options.camera_facing));
        self.camera_size
            .set_text(options.camera_size.as_deref().unwrap_or(""));
        self.camera_fps
            .set_value(options.camera_fps.unwrap_or(0) as f64);
        self.camera_zoom
            .set_text(options.camera_zoom.as_deref().unwrap_or(""));
        self.camera_torch.set_active(options.camera_torch);
        self.camera_high_speed.set_active(options.camera_high_speed);

        self.control.set_active(options.control);
        self.screen_off.set_active(options.turn_screen_off);
        self.stay_awake.set_active(options.stay_awake);
        self.show_touches.set_active(options.show_touches);
        self.keyboard
            .set_selected(combo_index(&KEYBOARD_MODES, &options.keyboard));
        self.mouse
            .set_selected(combo_index(&MOUSE_MODES, &options.mouse));
        self.gamepad
            .set_selected(combo_index(&GAMEPAD_MODES, &options.gamepad));
        self.otg.set_active(options.otg);
        self.keep_active.set_active(options.keep_active);
        self.disable_screensaver
            .set_active(options.disable_screensaver);
        self.no_power_on.set_active(options.no_power_on);

        self.record
            .set_text(options.record.as_deref().unwrap_or(""));
        self.record_format
            .set_selected(combo_index(&RECORD_FORMATS, &options.record_format));
        self.time_limit
            .set_value(options.time_limit.unwrap_or(0) as f64);
        self.no_playback.set_active(options.no_playback);

        self.always_on_top.set_active(options.always_on_top);
        self.fullscreen.set_active(options.fullscreen);
        self.borderless.set_active(options.window_borderless);
        self.power_off.set_active(options.power_off_on_close);
        self.window_title
            .set_text(options.window_title.as_deref().unwrap_or(""));
        self.window_x
            .set_text(options.window_x.as_deref().unwrap_or(""));
        self.window_y
            .set_text(options.window_y.as_deref().unwrap_or(""));
        self.window_width
            .set_value(options.window_width.unwrap_or(0) as f64);
        self.window_height
            .set_value(options.window_height.unwrap_or(0) as f64);
        self.no_window.set_active(options.no_window);
        self.background_color
            .set_text(options.background_color.as_deref().unwrap_or(""));
        self.render_fit
            .set_selected(combo_index(&RENDER_FITS, &options.render_fit));

        self.raw.set_text(&join_raw_args(&options.raw_args));
        self.refresh();
    }

    fn set_camera_sensitive(&self, on: bool) {
        self.camera_id.set_sensitive(on);
        self.camera_facing.set_sensitive(on);
        self.camera_size.set_sensitive(on);
        self.camera_fps.set_sensitive(on);
        self.camera_zoom.set_sensitive(on);
        self.camera_torch.set_sensitive(on);
        self.camera_high_speed.set_sensitive(on);
    }

    /// The header's one button starts scrcpy while idle and stops the
    /// running session; the Mirror page no longer has a second Stop button.
    fn toggle_session(&self) {
        if self.running.get() || self.session.is_running() {
            self.set_status(&gettext("Stopping..."));
            self.session.stop();
        } else {
            self.start_session();
        }
    }

    fn start_session(&self) {
        let Some(device) = self
            .device
            .borrow()
            .clone()
            .filter(|device| device.state == DeviceState::Ready)
        else {
            self.set_status(&gettext("Select a ready device first"));
            return;
        };

        let Some(toolchain) = self.toolchain.as_ref() else {
            self.set_status(&gettext("scrcpy was not found"));
            return;
        };

        let raw = match split_raw_args(&self.raw.text()) {
            Ok(args) => args,
            Err(err) => {
                self.set_status(&format!("Raw arguments: {err}"));
                return;
            }
        };
        let mut options = self.read_options();
        options.raw_args = raw;
        let args = options.to_args(Some(&device.serial));
        let program = toolchain.scrcpy.display().to_string();
        let preview = options.preview(&program, Some(&device.serial));
        match self.session.start(toolchain, &args) {
            Ok(()) => {
                self.logs.append(&format!("$ {preview}"));
                self.set_running(true);
                self.set_status(&gettext(
                    "Running - scrcpy opened its own window; stop to change options.",
                ));
            }
            Err(err) => self.set_status(&err),
        }
    }

    fn read_options(&self) -> ScrcpyOptions {
        ScrcpyOptions {
            max_size: positive(self.max_size.value()),
            video_bit_rate: non_empty(self.bit_rate.text().to_string()),
            max_fps: positive(self.max_fps.value()),
            new_display: self.virtual_display.is_active().then(|| {
                (
                    self.virtual_width.value() as u32,
                    self.virtual_height.value() as u32,
                )
            }),
            video_codec: VideoCodec::ALL
                [(self.codec.selected() as usize).min(VideoCodec::ALL.len() - 1)],
            audio: self.audio.is_active(),
            control: self.control.is_active(),
            turn_screen_off: self.screen_off.is_active(),
            stay_awake: self.stay_awake.is_active(),
            always_on_top: self.always_on_top.is_active(),
            fullscreen: self.fullscreen.is_active(),
            window_borderless: self.borderless.is_active(),
            show_touches: self.show_touches.is_active(),
            power_off_on_close: self.power_off.is_active(),
            window_title: non_empty(self.window_title.text().to_string()),
            audio_source: picked(&AUDIO_SOURCES, self.audio_source.selected()),
            audio_codec: picked(&AUDIO_CODECS, self.audio_codec.selected()),
            audio_bit_rate: non_empty(self.audio_bit_rate.text().to_string()),
            audio_dup: self.audio_dup.is_active(),
            camera: self.camera.is_active(),
            camera_id: non_empty(self.camera_id.text().to_string()),
            camera_facing: picked(&CAMERA_FACINGS, self.camera_facing.selected()),
            camera_size: non_empty(self.camera_size.text().to_string()),
            camera_fps: positive(self.camera_fps.value()),
            camera_zoom: non_empty(self.camera_zoom.text().to_string()),
            camera_torch: self.camera_torch.is_active(),
            camera_high_speed: self.camera_high_speed.is_active(),
            keyboard: picked(&KEYBOARD_MODES, self.keyboard.selected()),
            mouse: picked(&MOUSE_MODES, self.mouse.selected()),
            gamepad: picked(&GAMEPAD_MODES, self.gamepad.selected()),
            otg: self.otg.is_active(),
            keep_active: self.keep_active.is_active(),
            disable_screensaver: self.disable_screensaver.is_active(),
            no_power_on: self.no_power_on.is_active(),
            record: non_empty(self.record.text().to_string()),
            record_format: picked(&RECORD_FORMATS, self.record_format.selected()),
            time_limit: positive(self.time_limit.value()),
            no_playback: self.no_playback.is_active(),
            window_x: non_empty(self.window_x.text().to_string()),
            window_y: non_empty(self.window_y.text().to_string()),
            window_width: positive(self.window_width.value()),
            window_height: positive(self.window_height.value()),
            no_window: self.no_window.is_active(),
            background_color: non_empty(self.background_color.text().to_string()),
            render_fit: picked(&RENDER_FITS, self.render_fit.selected()),
            raw_args: Vec::new(),
        }
    }
}

fn positive(value: f64) -> Option<u32> {
    (value >= 1.0).then_some(value as u32)
}

fn combo(title: &str, items: &[&str]) -> adw::ComboRow {
    let model = gtk::StringList::new(items);
    adw::ComboRow::builder()
        .title(title)
        .model(&model)
        .selected(0)
        .build()
}

fn entry(title: &str) -> adw::EntryRow {
    adw::EntryRow::builder().title(title).build()
}

fn switch_row(title: &str) -> adw::SwitchRow {
    adw::SwitchRow::builder().title(title).build()
}

fn spin(title: &str, max: f64) -> adw::SpinRow {
    let row = adw::SpinRow::with_range(0.0, max, 1.0);
    row.set_title(title);
    row
}

fn hint(text: &str) -> gtk::Label {
    let label = gtk::Label::builder()
        .label(text)
        .xalign(0.0)
        .wrap(true)
        .margin_top(4)
        .margin_bottom(4)
        .margin_start(12)
        .margin_end(12)
        .build();
    label.add_css_class("dim-label");
    label
}

fn picked(values: &[&str], selected: u32) -> Option<String> {
    let index = selected as usize;
    if index == 0 {
        None
    } else {
        values.get(index - 1).map(|value| (*value).to_owned())
    }
}

fn combo_index(values: &[&str], value: &Option<String>) -> u32 {
    value
        .as_deref()
        .and_then(|value| values.iter().position(|candidate| *candidate == value))
        .map(|index| index as u32 + 1)
        .unwrap_or(0)
}

fn video_codec_index(codec: VideoCodec) -> u32 {
    VideoCodec::ALL
        .iter()
        .position(|candidate| *candidate == codec)
        .unwrap_or(0) as u32
}

/// Resulting pixels after scrcpy's aspect-preserving `--max-size` limit.
fn scale_to_max(width: u32, height: u32, max: u32) -> (u32, u32) {
    if max == 0 || max >= width.max(height) {
        return (width, height);
    }

    let scale = max as f64 / width.max(height) as f64;
    (
        ((width as f64 * scale).round() as u32).max(1),
        ((height as f64 * scale).round() as u32).max(1),
    )
}

fn non_empty(value: String) -> Option<String> {
    let value = value.trim().to_owned();
    (!value.is_empty()).then_some(value)
}

#[cfg(test)]
mod tests {
    use super::scale_to_max;

    #[test]
    fn scales_to_the_longest_side() {
        assert_eq!(scale_to_max(1080, 2460, 1024), (450, 1024));
        assert_eq!(scale_to_max(1280, 720, 640), (640, 360));
        assert_eq!(scale_to_max(1080, 2460, 0), (1080, 2460));
        assert_eq!(scale_to_max(1080, 2460, 4000), (1080, 2460));
    }
}
