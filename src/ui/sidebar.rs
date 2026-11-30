// SPDX-License-Identifier: GPL-3.0-or-later

//! The collapsible left sidebar. After CR-1 it holds only the selected
//! device's mockup and info groups (DESIGN S2, R4/R5/R13); the device list
//! lives in the header device menu.

use std::cell::RefCell;
use std::rc::Rc;

use adw::prelude::*;
use gtk::gio;

use crate::core::adb::Device;
use crate::core::device_info::DeviceInfo;
use crate::core::toolchain::Toolchain;
use crate::ui::device_card::DeviceCard;

#[derive(Clone)]
pub struct Sidebar {
    root: gtk::Box,
    card: DeviceCard,
}

impl Sidebar {
    pub fn new(
        settings: &gio::Settings,
        toolchain: Option<Toolchain>,
        info: Rc<RefCell<Option<DeviceInfo>>>,
        on_info: Rc<dyn Fn()>,
    ) -> Self {
        let root = gtk::Box::new(gtk::Orientation::Horizontal, 0);
        root.add_css_class("background");

        let scrolled = gtk::ScrolledWindow::builder()
            .hscrollbar_policy(gtk::PolicyType::Never)
            .vexpand(true)
            .hexpand(true)
            .build();

        let card = DeviceCard::new(settings, toolchain, info, on_info);
        scrolled.set_child(Some(card.widget()));
        root.append(&scrolled);
        root.append(&gtk::Separator::new(gtk::Orientation::Vertical));

        Self { root, card }
    }

    pub fn widget(&self) -> &gtk::Box {
        &self.root
    }

    pub fn show(&self, device: Option<Device>) {
        self.card.show(device);
    }
}
