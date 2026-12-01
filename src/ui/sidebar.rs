// SPDX-License-Identifier: GPL-3.0-or-later

//! The collapsible left sidebar: the device popover (CR-15) at the top, the
//! selected device's card, and the file transfer shortcuts at the bottom
//! (DESIGN S2, CR-12).

use std::cell::RefCell;
use std::rc::Rc;

use adw::prelude::*;
use gettextrs::gettext;

use crate::core::adb::Device;
use crate::core::device_info::DeviceInfo;
use crate::core::live_info::LiveInfo;
use crate::core::toolchain::Toolchain;
use crate::ui::device_card::DeviceCard;
use crate::ui::widgets::device_mockup::TransferStatus;

#[derive(Clone)]
pub struct Sidebar {
    root: gtk::Box,
    card: DeviceCard,
}

/// Callbacks the window gives the sidebar; grouped to keep the constructor small.
pub struct SidebarCallbacks {
    pub on_info: Rc<dyn Fn()>,
    pub on_live: Rc<dyn Fn()>,
    pub on_details: Rc<dyn Fn()>,
    pub on_show_transfers: Rc<dyn Fn()>,
    pub on_send_files: Rc<dyn Fn()>,
    pub on_install_apks: Rc<dyn Fn()>,
}

impl Sidebar {
    pub fn new(
        device_switcher: &impl IsA<gtk::Widget>,
        toolchain: Option<Toolchain>,
        info: Rc<RefCell<Option<DeviceInfo>>>,
        live: Rc<RefCell<Option<LiveInfo>>>,
        callbacks: SidebarCallbacks,
    ) -> Self {
        let SidebarCallbacks {
            on_info,
            on_live,
            on_details,
            on_show_transfers,
            on_send_files,
            on_install_apks,
        } = callbacks;

        let root = gtk::Box::new(gtk::Orientation::Horizontal, 0);
        root.add_css_class("background");

        let column = gtk::Box::new(gtk::Orientation::Vertical, 0);
        column.set_vexpand(true);

        // CR-15: the device popover sits at the top of the sidebar, above the
        // mockup. It stays a popover (device list + Add device).
        let switcher_row = gtk::Box::new(gtk::Orientation::Horizontal, 0);
        switcher_row.set_halign(gtk::Align::Center);
        switcher_row.set_margin_top(12);
        switcher_row.set_margin_start(12);
        switcher_row.set_margin_end(12);
        switcher_row.append(device_switcher);

        let center = gtk::Box::new(gtk::Orientation::Vertical, 0);
        center.set_vexpand(true);
        let top_spacer = gtk::Box::new(gtk::Orientation::Vertical, 0);
        top_spacer.set_vexpand(true);
        center.append(&top_spacer);
        let card = DeviceCard::new(
            toolchain,
            info,
            live,
            on_info,
            on_live,
            on_details,
            on_show_transfers,
        );
        card.widget().set_hexpand(true);
        center.append(card.widget());
        let bottom_spacer = gtk::Box::new(gtk::Orientation::Vertical, 0);
        bottom_spacer.set_vexpand(true);
        center.append(&bottom_spacer);

        let actions = gtk::Box::new(gtk::Orientation::Horizontal, 6);
        actions.set_halign(gtk::Align::Center);
        actions.set_margin_top(6);
        actions.set_margin_bottom(12);
        actions.set_margin_start(12);
        actions.set_margin_end(12);

        let send = gtk::Button::with_label(&gettext("Send files"));
        send.add_css_class("flat");
        let install = gtk::Button::with_label(&gettext("Install APKs"));
        install.add_css_class("flat");

        send.connect_clicked({
            let on_send_files = Rc::clone(&on_send_files);
            move |_| on_send_files()
        });
        install.connect_clicked({
            let on_install_apks = Rc::clone(&on_install_apks);
            move |_| on_install_apks()
        });

        actions.append(&send);
        actions.append(&install);

        column.append(&switcher_row);
        column.append(&center);
        column.append(&actions);
        root.append(&column);
        root.append(&gtk::Separator::new(gtk::Orientation::Vertical));

        Self { root, card }
    }

    pub fn widget(&self) -> &gtk::Box {
        &self.root
    }

    pub fn show(&self, device: Option<Device>) {
        self.card.show(device);
    }

    pub fn set_transfer_status(&self, status: TransferStatus) {
        self.card.set_transfer_status(status);
    }
}
