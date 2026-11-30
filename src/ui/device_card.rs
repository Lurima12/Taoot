// SPDX-License-Identifier: GPL-3.0-or-later

//! Sidebar device card: mockup, name, connection/battery caption and a
//! Details button. The seven info groups live in the "Device details" dialog
//! (CR-5).

use std::cell::{Cell, RefCell};
use std::rc::Rc;

use adw::prelude::*;
use gettextrs::gettext;
use gtk::gio;
use gtk::glib;

use crate::core::adb::{Device, DeviceState};
use crate::core::device_info::{self, DeviceInfo, FormFactor};
use crate::core::toolchain::Toolchain;
use crate::ui::widgets::device_mockup::DeviceMockup;

#[derive(Clone)]
pub struct DeviceCard {
    root: gtk::Box,
    placeholder: gtk::Label,
    content: gtk::Box,
    mockup: DeviceMockup,
    name: gtk::Label,
    caption: gtk::Label,
    toolchain: Option<Toolchain>,
    info: Rc<RefCell<Option<DeviceInfo>>>,
    on_info: Rc<dyn Fn()>,
    on_details: Rc<dyn Fn()>,
    current: Rc<RefCell<Option<Device>>>,
    generation: Rc<Cell<u64>>,
}

impl DeviceCard {
    pub fn new(
        toolchain: Option<Toolchain>,
        info: Rc<RefCell<Option<DeviceInfo>>>,
        on_info: Rc<dyn Fn()>,
        on_details: Rc<dyn Fn()>,
    ) -> Self {
        let root = gtk::Box::new(gtk::Orientation::Vertical, 12);
        root.set_margin_top(12);
        root.set_margin_bottom(12);
        root.set_margin_start(12);
        root.set_margin_end(12);

        let placeholder = gtk::Label::builder()
            .label(gettext("No device selected"))
            .wrap(true)
            .justify(gtk::Justification::Center)
            .build();
        placeholder.add_css_class("dim-label");
        root.append(&placeholder);

        let content = gtk::Box::new(gtk::Orientation::Vertical, 8);
        content.set_visible(false);

        let mockup = DeviceMockup::new();
        content.append(mockup.widget());

        let name = gtk::Label::builder()
            .wrap(true)
            .justify(gtk::Justification::Center)
            .build();
        name.add_css_class("title-4");
        content.append(&name);

        let caption = gtk::Label::new(None);
        caption.add_css_class("dim-label");
        content.append(&caption);

        let details = gtk::Button::with_label(&gettext("Details"));
        details.set_halign(gtk::Align::Center);
        details.add_css_class("flat");
        content.append(&details);

        root.append(&content);

        let card = Self {
            root,
            placeholder,
            content,
            mockup,
            name,
            caption,
            toolchain,
            info,
            on_info,
            on_details,
            current: Rc::new(RefCell::new(None)),
            generation: Rc::new(Cell::new(0)),
        };

        let on_details_for_click = Rc::clone(&card.on_details);
        details.connect_clicked(move |_| on_details_for_click());

        card
    }

    pub fn widget(&self) -> &gtk::Box {
        &self.root
    }

    /// Show a device or, for `None` and non-ready states, a placeholder.
    pub fn show(&self, device: Option<Device>) {
        self.generation.set(self.generation.get().wrapping_add(1));
        let previous = self
            .current
            .borrow()
            .as_ref()
            .map(|device| device.serial.clone());
        let same_ready = device.as_ref().is_some_and(|device| {
            device.state.is_ready() && previous.as_deref() == Some(device.serial.as_str())
        });
        *self.current.borrow_mut() = device.clone();

        let Some(device) = device else {
            self.set_placeholder(&gettext("No device selected"));
            return;
        };

        match device.state {
            DeviceState::Ready => {
                if !same_ready {
                    self.clear_info();
                }
                self.placeholder.set_visible(false);
                self.content.set_visible(true);
                self.name.set_label(&device.name());
                self.caption.set_label(&format!(
                    "{} · {}",
                    connection_label(&device),
                    gettext("Loading...")
                ));
                self.mockup.set_form_factor(FormFactor::Phone);
                self.mockup
                    .set_description(&mockup_description(FormFactor::Phone, &device));
                self.start_load();
            }
            DeviceState::Unauthorized => {
                self.set_placeholder(&gettext("Allow USB debugging on the phone"));
            }
            DeviceState::Offline => self.set_placeholder(&gettext("Device offline")),
            DeviceState::Other(raw) => self.set_placeholder(&raw),
        }
    }

    fn start_load(&self) {
        let Some(device) = self.current.borrow().clone() else {
            return;
        };
        if !device.state.is_ready() {
            return;
        }

        let Some(toolchain) = self.toolchain.clone() else {
            self.clear_info();
            self.caption.set_label(&format!(
                "{} · {}",
                connection_label(&device),
                gettext("Unavailable")
            ));
            return;
        };

        let token = self.generation.get();
        let serial = device.serial.clone();

        let card = self.clone();
        glib::spawn_future_local(async move {
            let result = gio::spawn_blocking(move || device_info::load(&toolchain, &serial)).await;

            if card.generation.get() != token {
                return;
            }

            let Some(current) = card.current.borrow().clone() else {
                return;
            };

            let info = result.unwrap_or_default();
            *card.info.borrow_mut() = Some(info.clone());
            (card.on_info)();
            card.mockup.set_form_factor(info.form_factor);
            card.mockup
                .set_description(&mockup_description(info.form_factor, &current));
            card.name.set_label(&current.name());
            card.caption.set_label(&caption_text(&current, &info));
        });
    }

    fn set_placeholder(&self, text: &str) {
        self.clear_info();
        self.placeholder.set_label(text);
        self.placeholder.set_visible(true);
        self.content.set_visible(false);
    }

    fn clear_info(&self) {
        let had_info = self.info.borrow_mut().take().is_some();
        if had_info {
            (self.on_info)();
        }
    }
}

fn caption_text(device: &Device, info: &DeviceInfo) -> String {
    let connection = connection_label(device);

    match info.battery_level {
        Some(level) => format!("{connection} · {level}%"),
        None => connection,
    }
}

fn connection_label(device: &Device) -> String {
    if device.is_usb() {
        gettext("USB")
    } else {
        gettext("Wi-Fi")
    }
}

fn form_factor_label(form_factor: FormFactor) -> String {
    match form_factor {
        FormFactor::Phone => gettext("Phone"),
        FormFactor::Tablet => gettext("Tablet"),
    }
}

fn mockup_description(form_factor: FormFactor, device: &Device) -> String {
    format!(
        "{} · {} · {}",
        form_factor_label(form_factor),
        device.name(),
        connection_label(device)
    )
}
