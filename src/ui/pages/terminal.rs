// SPDX-License-Identifier: GPL-3.0-or-later

//! adb console page (DESIGN S4, M8).
//!
//! Commands are adb subcommands bound to the selected device; the parser lives
//! in `core/terminal.rs`. Output streams live, history uses Up/Down, and
//! destructive commands ask for confirmation.

use std::cell::{Cell, RefCell};
use std::rc::Rc;

use adw::prelude::*;
use gettextrs::gettext;
use gtk::glib;

use crate::core::adb::{Device, DeviceState};
use crate::core::terminal::{self, CommandSpec, Terminal, TerminalEvent};
use crate::core::toolchain::Toolchain;

#[derive(Clone)]
pub struct TerminalPage {
    root: gtk::Box,
    buffer: gtk::TextBuffer,
    view: gtk::TextView,
    entry: gtk::Entry,
    run: gtk::Button,
    stop: gtk::Button,
    terminal: Terminal,
    toolchain: Option<Toolchain>,
    current: Rc<RefCell<Option<Device>>>,
    history: Rc<RefCell<Vec<String>>>,
    history_pos: Rc<Cell<Option<usize>>>,
    running: Rc<Cell<bool>>,
}

impl TerminalPage {
    pub fn new(toolchain: Option<Toolchain>, current: Rc<RefCell<Option<Device>>>) -> Self {
        let root = gtk::Box::new(gtk::Orientation::Vertical, 0);

        let title = gtk::Label::builder()
            .label(gettext("adb console"))
            .xalign(0.0)
            .build();
        title.add_css_class("heading");
        title.set_hexpand(true);

        let clear = gtk::Button::with_label(&gettext("Clear"));
        clear.add_css_class("flat");
        let stop = gtk::Button::with_label(&gettext("Stop"));
        stop.add_css_class("flat");
        stop.set_sensitive(false);

        let toolbar = gtk::Box::new(gtk::Orientation::Horizontal, 6);
        toolbar.set_margin_top(6);
        toolbar.set_margin_bottom(6);
        toolbar.set_margin_start(12);
        toolbar.set_margin_end(12);
        toolbar.append(&title);
        toolbar.append(&clear);
        toolbar.append(&stop);

        let buffer = gtk::TextBuffer::new(None);
        let view = gtk::TextView::builder()
            .buffer(&buffer)
            .editable(false)
            .cursor_visible(false)
            .monospace(true)
            .wrap_mode(gtk::WrapMode::Char)
            .top_margin(8)
            .bottom_margin(8)
            .left_margin(10)
            .right_margin(10)
            .build();
        view.update_property(&[gtk::accessible::Property::Label(&gettext("Output"))]);
        let scrolled = gtk::ScrolledWindow::builder()
            .child(&view)
            .hexpand(true)
            .vexpand(true)
            .build();

        let prompt = gtk::Label::new(Some("$"));
        prompt.add_css_class("monospace");
        let entry = gtk::Entry::builder()
            .hexpand(true)
            .placeholder_text(gettext(
                "install app.apk | shell ls /sdcard | push file /sdcard/Download",
            ))
            .build();
        entry.update_property(&[gtk::accessible::Property::Label(&gettext("Command"))]);
        let run = gtk::Button::with_label(&gettext("Run"));
        run.add_css_class("suggested-action");
        let input = gtk::Box::new(gtk::Orientation::Horizontal, 6);
        input.set_margin_top(6);
        input.set_margin_bottom(8);
        input.set_margin_start(12);
        input.set_margin_end(12);
        input.append(&prompt);
        input.append(&entry);
        input.append(&run);

        root.append(&toolbar);
        root.append(&scrolled);
        root.append(&input);

        let (terminal, receiver) = Terminal::new();
        let page = Self {
            root,
            buffer,
            view,
            entry,
            run,
            stop,
            terminal,
            toolchain,
            current,
            history: Rc::new(RefCell::new(Vec::new())),
            history_pos: Rc::new(Cell::new(None)),
            running: Rc::new(Cell::new(false)),
        };

        let buffer_for_clear = page.buffer.clone();
        clear.connect_clicked(move |_| buffer_for_clear.set_text(""));

        let page_for_stop = page.clone();
        page.stop.connect_clicked(move |_| {
            page_for_stop.terminal.cancel();
            page_for_stop.append(&gettext("Stopping..."));
        });

        let page_for_enter = page.clone();
        page.entry
            .connect_activate(move |_| page_for_enter.run_current());

        let page_for_run = page.clone();
        page.run
            .connect_clicked(move |_| page_for_run.run_current());

        let page_for_keys = page.clone();
        let keys = gtk::EventControllerKey::new();
        keys.connect_key_pressed(move |_, keyval, _, _| match keyval {
            gtk::gdk::Key::Up => {
                page_for_keys.history_step(-1);
                glib::Propagation::Stop
            }
            gtk::gdk::Key::Down => {
                page_for_keys.history_step(1);
                glib::Propagation::Stop
            }
            _ => glib::Propagation::Proceed,
        });
        page.entry.add_controller(keys);

        let page_for_events = page.clone();
        glib::spawn_future_local(async move {
            while let Ok(event) = receiver.recv().await {
                match event {
                    TerminalEvent::Line(line) => page_for_events.append(&line),
                    TerminalEvent::Exited(code) => {
                        page_for_events.running.set(false);
                        page_for_events.stop.set_sensitive(false);
                        page_for_events.run.set_sensitive(true);
                        page_for_events.entry.set_sensitive(true);
                        page_for_events.entry.grab_focus();
                        page_for_events.append(&match code {
                            Some(code) => format!("[exit {code}]"),
                            None => gettext("[finished]"),
                        });
                    }
                }
            }
        });

        page
    }

    pub fn widget(&self) -> &gtk::Box {
        &self.root
    }

    /// Stop a running command when the window closes.
    pub fn shutdown(&self) {
        self.terminal.cancel();
    }

    fn run_current(&self) {
        if self.running.get() || self.terminal.is_running() {
            return;
        }

        let Some(device) = self
            .current
            .borrow()
            .clone()
            .filter(|device| device.state == DeviceState::Ready)
        else {
            self.append(&gettext("No ready device selected"));
            return;
        };
        let Some(toolchain) = self.toolchain.clone() else {
            self.append(&gettext("adb was not found"));
            return;
        };

        let line = self.entry.text().to_string();
        let spec = match terminal::parse(&line, &device.serial) {
            Ok(Some(spec)) => spec,
            Ok(None) => return,
            Err(err) => {
                self.append(&format!("! {err}"));
                return;
            }
        };

        self.remember(&line);
        self.entry.set_text("");
        self.append(&format!("$ {line}"));

        if spec.confirm {
            let body = format!("{}\n\n{}", spec.reason.clone().unwrap_or_default(), line);
            let dialog = adw::AlertDialog::builder()
                .heading(gettext("Run this command?"))
                .body(&body)
                .build();
            dialog.add_response("cancel", &gettext("Cancel"));
            dialog.add_response("run", &gettext("Run"));
            dialog.set_response_appearance("run", adw::ResponseAppearance::Destructive);

            let page = self.clone();
            dialog.connect_response(None, move |_, response| {
                if response == "run" {
                    page.start(&toolchain, &spec);
                }
            });
            dialog.present(Some(&self.root));
        } else {
            self.start(&toolchain, &spec);
        }
    }

    fn start(&self, toolchain: &Toolchain, spec: &CommandSpec) {
        match self.terminal.start(toolchain, &spec.argv) {
            Ok(()) => {
                self.running.set(true);
                self.stop.set_sensitive(true);
                self.run.set_sensitive(false);
                self.entry.set_sensitive(false);
            }
            Err(err) => self.append(&format!("! {err}")),
        }
    }

    fn remember(&self, line: &str) {
        let line = line.trim();
        if line.is_empty() {
            return;
        }
        let mut history = self.history.borrow_mut();
        if history.last().map(String::as_str) != Some(line) {
            history.push(line.to_owned());
            if history.len() > 100 {
                history.remove(0);
            }
        }
        self.history_pos.set(None);
    }

    fn history_step(&self, step: i32) {
        let history = self.history.borrow();
        if history.is_empty() {
            return;
        }

        let mut pos = self.history_pos.get().unwrap_or(history.len());
        if step < 0 {
            pos = pos.saturating_sub(1);
        } else {
            pos = (pos + 1).min(history.len());
        }

        if pos >= history.len() {
            self.history_pos.set(None);
            self.entry.set_text("");
        } else {
            self.history_pos.set(Some(pos));
            self.entry.set_text(&history[pos]);
        }
    }

    fn append(&self, text: &str) {
        let mut end = self.buffer.end_iter();
        self.buffer.insert(&mut end, text);
        self.buffer.insert(&mut end, "\n");
        self.view.scroll_to_iter(&mut end, 0.0, false, 0.0, 1.0);
    }
}
