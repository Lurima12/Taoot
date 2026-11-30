// SPDX-License-Identifier: GPL-3.0-or-later

//! Header-bar device selector (CR-1).
//!
//! The button shows the selected device; its popover holds the live device
//! list, "Device details" and "Add device". The left sidebar is reserved for
//! the mockup card (CR-5).

use std::cell::RefCell;
use std::rc::Rc;

use adw::prelude::*;
use gettextrs::gettext;

use crate::core::adb::{Device, DeviceState};
use crate::ui::devices::{self, DeviceList};

type SelectedCallback = Rc<dyn Fn(Option<String>)>;
type DetailsCallback = Rc<dyn Fn()>;

#[derive(Clone)]
pub struct DeviceSwitcher {
    button: gtk::MenuButton,
    label: gtk::Label,
    icon: gtk::Image,
    list: DeviceList,
    devices: Rc<RefCell<Vec<Device>>>,
    empty: gtk::Label,
    popover: gtk::Popover,
    details: adw::ActionRow,
    on_selected: Rc<RefCell<Option<SelectedCallback>>>,
    on_details: Rc<RefCell<Option<DetailsCallback>>>,
}

impl DeviceSwitcher {
    pub fn new() -> Self {
        let icon = gtk::Image::from_icon_name("phone-symbolic");
        let label = gtk::Label::builder()
            .label(gettext("No device"))
            .ellipsize(gtk::pango::EllipsizeMode::End)
            .max_width_chars(22)
            .build();

        let content = gtk::Box::new(gtk::Orientation::Horizontal, 6);
        content.append(&icon);
        content.append(&label);

        let list = DeviceList::new();

        let empty = gtk::Label::builder()
            .label(gettext("No devices found"))
            .wrap(true)
            .xalign(0.0)
            .margin_top(6)
            .margin_bottom(6)
            .margin_start(12)
            .margin_end(12)
            .build();
        empty.add_css_class("dim-label");
        empty.set_visible(false);

        let details = adw::ActionRow::builder()
            .title(gettext("Device details"))
            .subtitle(gettext("Model, display, battery and more"))
            .build();
        details.add_prefix(&gtk::Image::from_icon_name("dialog-information-symbolic"));
        details.set_sensitive(false);

        let add_device = adw::ActionRow::builder()
            .title(gettext("Add device"))
            .subtitle(gettext("Wireless pairing arrives in a later milestone"))
            .build();
        add_device.add_prefix(&gtk::Image::from_icon_name("list-add-symbolic"));
        add_device.set_sensitive(false);

        let add_list = gtk::ListBox::builder()
            .selection_mode(gtk::SelectionMode::None)
            .build();
        add_list.add_css_class("navigation-sidebar");
        add_list.append(&details);
        add_list.append(&add_device);

        let column = gtk::Box::new(gtk::Orientation::Vertical, 0);
        column.set_width_request(300);

        let heading = gtk::Label::builder()
            .label(gettext("Devices"))
            .xalign(0.0)
            .margin_top(12)
            .margin_bottom(6)
            .margin_start(18)
            .margin_end(12)
            .build();
        heading.add_css_class("heading");

        column.append(&heading);
        column.append(&empty);
        column.append(list.widget());
        column.append(&add_list);

        let popover = gtk::Popover::builder().child(&column).build();

        let button = gtk::MenuButton::builder()
            .child(&content)
            .popover(&popover)
            .tooltip_text(gettext("Choose device"))
            .build();
        button.add_css_class("flat");

        let switcher = Self {
            button,
            label,
            icon,
            list,
            devices: Rc::new(RefCell::new(Vec::new())),
            empty,
            popover,
            details,
            on_selected: Rc::new(RefCell::new(None)),
            on_details: Rc::new(RefCell::new(None)),
        };
        switcher.update_summary();

        let slot = Rc::clone(&switcher.on_details);
        let popover_for_details = switcher.popover.clone();
        switcher.details.connect_activated(move |_| {
            popover_for_details.popdown();
            if let Some(callback) = slot.borrow().as_ref() {
                callback();
            }
        });

        switcher
    }

    pub fn widget(&self) -> &gtk::MenuButton {
        &self.button
    }

    /// The text label, so the window can hide it in narrow layouts.
    pub fn label_widget(&self) -> &gtk::Label {
        &self.label
    }

    /// Replace the device list. The selected row drives the summary and, when
    /// a callback is connected, the device card and content page. Selection is
    /// emitted here once per update; opening the popover must not re-select.
    pub fn update(&self, devices: &[Device]) -> Option<String> {
        *self.devices.borrow_mut() = devices.to_vec();
        self.empty.set_visible(devices.is_empty());

        let selected = self.list.set_devices(devices);
        self.update_summary();

        let callback = self.on_selected.borrow().clone();
        if let Some(callback) = callback {
            callback(selected.clone());
        }

        selected
    }

    pub fn connect_selected<F>(&self, f: F)
    where
        F: Fn(Option<String>) + 'static,
    {
        let f = Rc::new(f);
        *self.on_selected.borrow_mut() = Some(Rc::new({
            let f = Rc::clone(&f);
            move |serial| f(serial)
        }));

        let devices = Rc::clone(&self.devices);
        let label = self.label.clone();
        let icon = self.icon.clone();
        let button = self.button.clone();
        let details = self.details.clone();
        let popover = self.popover.clone();
        let f = Rc::clone(&f);

        self.list.connect_activated(move |serial| {
            let device = devices
                .borrow()
                .iter()
                .find(|device| device.serial == serial)
                .cloned();

            apply_summary(&label, &icon, &button, &details, device.as_ref());
            popover.popdown();
            f(Some(serial));
        });
    }

    pub fn connect_details<F>(&self, f: F)
    where
        F: Fn() + 'static,
    {
        *self.on_details.borrow_mut() = Some(Rc::new(f));
    }

    fn update_summary(&self) {
        let device = self.list.selected_serial().and_then(|serial| {
            self.devices
                .borrow()
                .iter()
                .find(|device| device.serial == serial)
                .cloned()
        });

        apply_summary(
            &self.label,
            &self.icon,
            &self.button,
            &self.details,
            device.as_ref(),
        );
    }
}

fn apply_summary(
    label: &gtk::Label,
    icon: &gtk::Image,
    button: &gtk::MenuButton,
    details: &adw::ActionRow,
    device: Option<&Device>,
) {
    match device {
        Some(device) => {
            label.set_label(&device.name());
            icon.set_icon_name(Some(state_icon(&device.state)));
            button.set_tooltip_text(Some(&devices::subtitle(device)));
            details.set_sensitive(device.state.is_ready());
        }
        None => {
            label.set_label(&gettext("No device"));
            icon.set_icon_name(Some("phone-symbolic"));
            button.set_tooltip_text(Some(&gettext("Choose device")));
            details.set_sensitive(false);
        }
    }
}

fn state_icon(state: &DeviceState) -> &'static str {
    if state.is_ready() {
        "phone-symbolic"
    } else {
        "dialog-warning-symbolic"
    }
}
