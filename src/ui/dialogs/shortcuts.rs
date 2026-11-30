// SPDX-License-Identifier: GPL-3.0-or-later

//! scrcpy shortcut reference (M8).
//!
//! The keys are copied from the bundled `scrcpy 5.0 --help`; no binding is
//! invented here. The reference is a compact 2–3 column grid.

use adw::prelude::*;
use gettextrs::gettext;

pub fn present(parent: &impl IsA<gtk::Widget>) {
    let dialog = adw::Dialog::builder()
        .title(gettext("Shortcuts"))
        .content_width(840)
        .content_height(720)
        .build();

    let header = adw::HeaderBar::new();
    header.set_title_widget(Some(&adw::WindowTitle::new(
        &gettext("Shortcuts"),
        &gettext("While mirroring in scrcpy"),
    )));
    let close = gtk::Button::with_label(&gettext("Close"));
    header.pack_end(&close);

    let note = gtk::Label::builder()
        .label(gettext(
            "MOD is left Alt or left Super by default; it is changed with --shortcut-mod.",
        ))
        .xalign(0.0)
        .wrap(true)
        .build();
    note.add_css_class("dim-label");

    let content = gtk::Box::new(gtk::Orientation::Vertical, 18);
    content.set_margin_top(18);
    content.set_margin_bottom(18);
    content.set_margin_start(18);
    content.set_margin_end(18);
    content.append(&note);

    content.append(&section(
        &gettext("Device navigation"),
        &[
            (gettext("Home"), "MOD+H · middle-click".to_owned()),
            (
                gettext("Back"),
                "MOD+B · MOD+Backspace · right-click (screen on)".to_owned(),
            ),
            (
                gettext("App switch (recent)"),
                "MOD+S · 4th-click".to_owned(),
            ),
            (gettext("Menu"), "MOD+M".to_owned()),
            (
                gettext("Notifications"),
                "MOD+N · MOD+Shift+N · 5th-click".to_owned(),
            ),
            (gettext("Volume up / down"), "MOD+Up / MOD+Down".to_owned()),
            (
                gettext("Power"),
                "MOD+P · right-click when the screen is off".to_owned(),
            ),
            (gettext("Screen off / on"), "MOD+O / MOD+Shift+O".to_owned()),
            (gettext("Rotate device screen"), "MOD+R".to_owned()),
        ],
    ));

    content.append(&section(
        &gettext("Gestures"),
        &[
            (gettext("Tap"), "left-click".to_owned()),
            (
                gettext("Swipe left/right/up/down"),
                "click and drag".to_owned(),
            ),
            (gettext("Scroll"), "mouse wheel".to_owned()),
            (
                gettext("Pinch and rotate"),
                "Ctrl+click-drag from the center".to_owned(),
            ),
            (
                gettext("Tilt vertically / horizontally"),
                "Shift+click-drag / Ctrl+Shift+click-drag".to_owned(),
            ),
        ],
    ));

    content.append(&section(
        &gettext("Window"),
        &[
            (gettext("Fullscreen"), "MOD+F · F11".to_owned()),
            (gettext("Rotate display"), "MOD+Left / MOD+Right".to_owned()),
            (
                gettext("Flip display"),
                "MOD+Shift+Left/Right · MOD+Shift+Up/Down".to_owned(),
            ),
            (
                gettext("Pause / unpause / reset"),
                "MOD+Z / MOD+Shift+Z / MOD+Shift+R".to_owned(),
            ),
            (
                gettext("Resize"),
                "MOD+G (1:1) · MOD+W or double-click the black borders".to_owned(),
            ),
            (gettext("Quit"), "MOD+Q".to_owned()),
        ],
    ));

    content.append(&section(
        &gettext("Clipboard"),
        &[
            (gettext("Copy / cut"), "MOD+C / MOD+X".to_owned()),
            (
                gettext("Paste"),
                "MOD+V (clipboard then paste) · MOD+Shift+V (text)".to_owned(),
            ),
        ],
    ));

    content.append(&section(
        &gettext("Camera (Android 12+)"),
        &[
            (
                gettext("Torch"),
                "MOD+T (on) · MOD+Shift+T (off)".to_owned(),
            ),
            (gettext("Zoom"), "MOD+Up / MOD+Down".to_owned()),
        ],
    ));

    content.append(&section(
        &gettext("Files on the scrcpy window"),
        &[
            (gettext("Drop an APK"), gettext("Install it on the device")),
            (
                gettext("Drop another file"),
                gettext("Push it to scrcpy's --push-target"),
            ),
        ],
    ));

    let clamp = adw::Clamp::new();
    clamp.set_maximum_size(960);
    clamp.set_child(Some(&content));

    let scrolled = gtk::ScrolledWindow::builder()
        .hscrollbar_policy(gtk::PolicyType::Never)
        .vexpand(true)
        .child(&clamp)
        .build();

    let toolbar = adw::ToolbarView::new();
    toolbar.add_top_bar(&header);
    toolbar.set_content(Some(&scrolled));
    dialog.set_child(Some(&toolbar));

    let dialog_for_close = dialog.clone();
    close.connect_clicked(move |_| {
        dialog_for_close.close();
    });
    dialog.present(Some(parent));
}

fn section(title: &str, rows: &[(String, String)]) -> gtk::Box {
    let heading = gtk::Label::builder().label(title).xalign(0.0).build();
    heading.add_css_class("heading");

    let flow = gtk::FlowBox::builder()
        .selection_mode(gtk::SelectionMode::None)
        .max_children_per_line(3)
        .min_children_per_line(2)
        .column_spacing(8)
        .row_spacing(8)
        .homogeneous(true)
        .build();

    for (action, keys) in rows {
        flow.insert(&chip(action, keys), -1);
    }

    let section = gtk::Box::new(gtk::Orientation::Vertical, 6);
    section.append(&heading);
    section.append(&flow);
    section
}

fn chip(action: &str, keys: &str) -> gtk::Box {
    let action_label = gtk::Label::builder()
        .label(action)
        .xalign(0.0)
        .wrap(true)
        .build();
    action_label.add_css_class("heading");

    let keys_label = gtk::Label::builder()
        .label(keys)
        .xalign(0.0)
        .wrap(true)
        .selectable(true)
        .build();
    keys_label.add_css_class("dim-label");

    let inner = gtk::Box::new(gtk::Orientation::Vertical, 3);
    inner.set_margin_top(10);
    inner.set_margin_bottom(10);
    inner.set_margin_start(12);
    inner.set_margin_end(12);
    inner.append(&action_label);
    inner.append(&keys_label);

    let card = gtk::Box::new(gtk::Orientation::Vertical, 0);
    card.add_css_class("card");
    card.append(&inner);
    card
}
