// SPDX-License-Identifier: GPL-3.0-or-later

//! Bounded scrcpy/adb output view (DESIGN S5, M4).
//!
//! A plain `GtkTextView` keeps the first M4 slice small; the bounded history
//! and per-session grouping arrive with the full Logs page.

use adw::prelude::*;
use gettextrs::gettext;

use crate::core::session::SessionEvent;

#[derive(Clone)]
pub struct LogsPage {
    root: gtk::Box,
    buffer: gtk::TextBuffer,
    view: gtk::TextView,
}

impl LogsPage {
    pub fn new() -> Self {
        let buffer = gtk::TextBuffer::new(None);
        let view = gtk::TextView::builder()
            .buffer(&buffer)
            .editable(false)
            .cursor_visible(false)
            .monospace(true)
            .wrap_mode(gtk::WrapMode::WordChar)
            .top_margin(8)
            .bottom_margin(8)
            .left_margin(10)
            .right_margin(10)
            .build();

        let scrolled = gtk::ScrolledWindow::builder()
            .child(&view)
            .hexpand(true)
            .vexpand(true)
            .build();

        let clear = gtk::Button::builder()
            .icon_name("edit-clear-symbolic")
            .tooltip_text(gettext("Clear Logs"))
            .halign(gtk::Align::End)
            .margin_top(6)
            .margin_end(6)
            .build();
        clear.add_css_class("flat");

        let buffer_for_clear = buffer.clone();
        clear.connect_clicked(move |_| buffer_for_clear.set_text(""));

        let root = gtk::Box::new(gtk::Orientation::Vertical, 0);
        root.append(&clear);
        root.append(&scrolled);

        Self { root, buffer, view }
    }

    pub fn widget(&self) -> &gtk::Box {
        &self.root
    }

    pub fn append_event(&self, event: &SessionEvent) -> bool {
        match event {
            SessionEvent::Output(line) => {
                self.append(line);
                false
            }
            SessionEvent::Exited(code) => {
                match code {
                    Some(code) => self.append(&format!("scrcpy exited with code {code}")),
                    None => self.append("scrcpy exited"),
                }
                true
            }
        }
    }

    pub fn append(&self, line: &str) {
        let mut end = self.buffer.end_iter();
        self.buffer.insert(&mut end, line);
        self.buffer.insert(&mut end, "\n");
        self.view.scroll_to_iter(&mut end, 0.0, false, 0.0, 1.0);
    }
}
