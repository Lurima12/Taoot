// SPDX-License-Identifier: GPL-3.0-or-later

use std::cell::RefCell;
use std::rc::Rc;

use adw::prelude::*;
use gettextrs::gettext;

use crate::core::adb::{Device, DeviceState};

type DetailsCallback = Rc<dyn Fn(Device)>;

/// The device list shown in the header device menu (CR-1).
#[derive(Clone)]
pub struct DeviceList {
    list: gtk::ListBox,
    on_details: Rc<RefCell<Option<DetailsCallback>>>,
}

impl DeviceList {
    pub fn new() -> Self {
        let list = gtk::ListBox::builder()
            .selection_mode(gtk::SelectionMode::Single)
            .valign(gtk::Align::Start)
            .build();
        list.add_css_class("navigation-sidebar");

        Self {
            list,
            on_details: Rc::new(RefCell::new(None)),
        }
    }

    pub fn widget(&self) -> &gtk::ListBox {
        &self.list
    }

    /// Replace the rows, keeping the selected device when it is still attached
    /// and otherwise selecting the first one. Returns the selected serial.
    pub fn set_devices(&self, devices: &[Device]) -> Option<String> {
        let previous = self.selected_serial();

        while let Some(row) = self.list.row_at_index(0) {
            self.list.remove(&row);
        }

        let selected = previous
            .filter(|serial| devices.iter().any(|device| &device.serial == serial))
            .or_else(|| devices.first().map(|device| device.serial.clone()));

        let mut selected_row = None;
        let details = self.on_details.borrow().clone();

        for device in devices {
            let row = device_row(device);
            row.set_widget_name(&device.serial);
            if let Some(callback) = &details {
                let callback = Rc::clone(callback);
                let target = device.clone();
                let info = gtk::Button::builder()
                    .icon_name("dialog-information-symbolic")
                    .tooltip_text(gettext("Detail"))
                    .valign(gtk::Align::Center)
                    .build();
                info.add_css_class("flat");
                info.update_property(&[gtk::accessible::Property::Label(&gettext("Detail"))]);
                info.connect_clicked(move |_| callback(target.clone()));
                row.add_suffix(&info);
            }
            self.list.append(&row);

            if selected.as_deref() == Some(device.serial.as_str()) {
                selected_row = Some(row);
            }
        }

        if let Some(row) = selected_row {
            self.list.select_row(Some(&row));
        }

        selected
    }

    pub fn selected_serial(&self) -> Option<String> {
        self.list
            .selected_row()
            .map(|row| row.widget_name().to_string())
    }

    /// A per-device "Detail" button was pressed.
    pub fn connect_details<F>(&self, f: F)
    where
        F: Fn(Device) + 'static,
    {
        *self.on_details.borrow_mut() = Some(Rc::new(f));
    }

    /// A user chose a row (single click or Enter), not an automatic
    /// re-selection while the list is rebuilt or the popover is mapped.
    pub fn connect_activated<F>(&self, f: F)
    where
        F: Fn(String) + 'static,
    {
        self.list.set_activate_on_single_click(true);
        self.list.connect_row_activated(move |_, row| {
            f(row.widget_name().to_string());
        });
    }
}

fn device_row(device: &Device) -> adw::ActionRow {
    let row = adw::ActionRow::builder()
        .title(device.name())
        .subtitle(subtitle(device))
        .build();

    row.add_prefix(&gtk::Image::from_icon_name("phone-symbolic"));

    if !device.state.is_ready() {
        row.add_suffix(&gtk::Image::from_icon_name("dialog-warning-symbolic"));
    }

    row
}

pub(crate) fn subtitle(device: &Device) -> String {
    let connection = if device.is_usb() {
        gettext("USB")
    } else {
        gettext("Wi-Fi")
    };

    let state = match &device.state {
        DeviceState::Ready => gettext("Ready"),
        DeviceState::Unauthorized => gettext("Allow USB debugging on the phone"),
        DeviceState::Offline => gettext("Offline"),
        DeviceState::Other(raw) => raw.clone(),
    };

    if device.is_usb() {
        format!("{connection} · {state}")
    } else {
        format!("{connection} · {} · {state}", device.serial)
    }
}
