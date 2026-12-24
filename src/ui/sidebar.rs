// SPDX-License-Identifier: GPL-3.0-or-later

//! The collapsible left sidebar: the device popover (CR-15) at the top, the
//! selected device's card, and the file transfer shortcuts at the bottom
//! (DESIGN S2, CR-12).

use std::rc::Rc;

use adw::prelude::*;
use gettextrs::gettext;

use crate::core::adb::Device;
use crate::core::toolchain::Toolchain;
use crate::ui::device_card::DeviceCard;
use crate::ui::state::SharedState;
use crate::ui::widgets::device_mockup::TransferStatus;

#[derive(Clone)]
pub struct Sidebar {
    root: adw::ToolbarView,
    card: DeviceCard,
}

/// Callbacks the window gives the sidebar; grouped to keep the constructor small.
pub struct SidebarCallbacks {
    pub on_info: Rc<dyn Fn()>,
    pub on_live: Rc<dyn Fn()>,
    pub on_show_transfers: Rc<dyn Fn()>,
    pub on_send_files: Rc<dyn Fn()>,
    pub on_install_apks: Rc<dyn Fn()>,
    pub on_commands: Rc<dyn Fn()>,
    pub on_remote_input: Rc<dyn Fn()>,
}

impl Sidebar {
    pub fn new(
        device_switcher: &impl IsA<gtk::Widget>,
        toolchain: Option<Toolchain>,
        state: SharedState,
        callbacks: SidebarCallbacks,
    ) -> Self {
        let SidebarCallbacks {
            on_info,
            on_live,
            on_show_transfers,
            on_send_files,
            on_install_apks,
            on_commands,
            on_remote_input,
        } = callbacks;

        let root = adw::ToolbarView::new();

        let column = gtk::Box::new(gtk::Orientation::Vertical, 0);
        column.set_vexpand(true);

        let center = gtk::Box::new(gtk::Orientation::Vertical, 0);
        center.set_vexpand(true);
        let top_spacer = gtk::Box::new(gtk::Orientation::Vertical, 0);
        top_spacer.set_vexpand(true);
        center.append(&top_spacer);
        let card = DeviceCard::new(toolchain, state, on_info, on_live, on_show_transfers);
        card.widget().set_hexpand(true);
        center.append(card.widget());
        let bottom_spacer = gtk::Box::new(gtk::Orientation::Vertical, 0);
        bottom_spacer.set_vexpand(true);
        center.append(&bottom_spacer);

        // CR-30/CR-44: this pane's header has Remote input at the start, the
        // device switcher in the centre, and Commands at the end, level with
        // the content pane's header. Ring lives in the content header instead.
        let header = adw::HeaderBar::new();
        header.set_show_start_title_buttons(false);
        header.set_show_end_title_buttons(false);

        let remote_input = gtk::Button::builder()
            .icon_name("input-touchpad-symbolic")
            .tooltip_text(gettext("Remote input"))
            .build();
        remote_input.add_css_class("flat");
        remote_input.connect_clicked({
            let on_remote_input = Rc::clone(&on_remote_input);
            move |_| on_remote_input()
        });
        header.pack_start(&remote_input);

        header.set_title_widget(Some(device_switcher));

        let commands = gtk::Button::builder()
            .icon_name("system-run-symbolic")
            .tooltip_text(gettext("Commands"))
            .build();
        commands.add_css_class("flat");
        commands.connect_clicked({
            let on_commands = Rc::clone(&on_commands);
            move |_| on_commands()
        });
        header.pack_end(&commands);
        root.add_top_bar(&header);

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

        column.append(&center);
        column.append(&actions);
        root.set_content(Some(&column));

        Self { root, card }
    }

    pub fn refresh_plugins(&self) {
        self.card.refresh_plugins();
    }

    pub fn widget(&self) -> &adw::ToolbarView {
        &self.root
    }

    pub fn show(&self, device: Option<Device>) {
        self.card.show(device);
    }

    pub fn set_transfer_status(&self, status: TransferStatus) {
        self.card.set_transfer_status(status);
    }
}
