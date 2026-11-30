// SPDX-License-Identifier: GPL-3.0-or-later

//! Add device / wireless pairing dialog (DESIGN S1, M6).
//!
//! mDNS discovery and adb calls run on a worker; the pairing code is only read
//! from the entry and passed to `adb pair` as an argument. It is never shown in
//! the status banner, logged, or saved.

use std::cell::RefCell;
use std::rc::Rc;

use adw::prelude::*;
use gettextrs::gettext;
use gtk::{gio, glib};

use crate::core::adb::{Device, DeviceState};
use crate::core::saved_devices::{self, SavedDevice};
use crate::core::toolchain::Toolchain;
use crate::core::wireless::{self, MdnsService, ServiceKind};

type ReloadCallback = Rc<dyn Fn()>;

pub fn present(
    parent: &impl IsA<gtk::Widget>,
    toolchain: Option<Toolchain>,
    current: Option<Device>,
) {
    let dialog = adw::Dialog::builder()
        .title(gettext("Add device"))
        .content_width(560)
        .content_height(680)
        .build();

    let header = adw::HeaderBar::new();
    let refresh_button = gtk::Button::builder()
        .icon_name("view-refresh-symbolic")
        .tooltip_text(gettext("Search again"))
        .build();
    header.pack_end(&refresh_button);
    header.set_title_widget(Some(&adw::WindowTitle::new(
        &gettext("Add device"),
        &gettext("Pair or connect over Wi-Fi"),
    )));

    let banner = adw::Banner::new("");
    banner.set_revealed(false);

    let page = adw::PreferencesPage::new();

    let discovered = gtk::ListBox::new();
    discovered.add_css_class("boxed-list");
    let discovered_group = adw::PreferencesGroup::builder()
        .title(gettext("Discovered"))
        .build();
    discovered_group.add(&discovered);
    let discovered_hint = hint(&gettext(
        "Enable Wireless debugging on the phone and keep both devices on the same network.",
    ));
    discovered_group.add(&discovered_hint);
    page.add(&discovered_group);

    let address = adw::EntryRow::builder()
        .title(gettext("IP address and port"))
        .build();
    address.set_tooltip_text(Some(&gettext("For example 192.0.2.42:5555")));
    let code = adw::EntryRow::builder()
        .title(gettext("Pairing code"))
        .build();
    code.set_tooltip_text(Some(&gettext("The six-digit code shown on the phone")));

    let pair_button = gtk::Button::with_label(&gettext("Pair"));
    let connect_button = gtk::Button::with_label(&gettext("Connect"));
    let manual_buttons = gtk::Box::new(gtk::Orientation::Horizontal, 6);
    manual_buttons.set_margin_top(6);
    manual_buttons.set_margin_bottom(6);
    manual_buttons.set_margin_start(6);
    manual_buttons.set_margin_end(6);
    manual_buttons.set_halign(gtk::Align::End);
    manual_buttons.append(&pair_button);
    manual_buttons.append(&connect_button);

    let manual_group = adw::PreferencesGroup::builder()
        .title(gettext("Pair or connect manually"))
        .build();
    manual_group.add(&address);
    manual_group.add(&code);
    manual_group.add(&manual_buttons);
    page.add(&manual_group);

    let saved_list = gtk::ListBox::new();
    saved_list.add_css_class("boxed-list");
    let saved_name = adw::EntryRow::builder()
        .title(gettext("Save address as"))
        .build();
    let save_saved = gtk::Button::with_label(&gettext("Save"));
    save_saved.add_css_class("suggested-action");
    let save_saved_box = gtk::Box::new(gtk::Orientation::Horizontal, 6);
    save_saved_box.set_margin_top(6);
    save_saved_box.set_margin_bottom(6);
    save_saved_box.set_margin_start(6);
    save_saved_box.set_margin_end(6);
    save_saved_box.set_halign(gtk::Align::End);
    save_saved_box.append(&save_saved);

    let saved_group = adw::PreferencesGroup::builder()
        .title(gettext("Saved devices"))
        .build();
    saved_group.add(&saved_list);
    saved_group.add(&saved_name);
    saved_group.add(&save_saved_box);
    page.add(&saved_group);

    let reload_saved: ReloadCallback = {
        let saved_list = saved_list.clone();
        let toolchain = toolchain.clone();
        let banner = banner.clone();
        let slot: Rc<RefCell<Option<ReloadCallback>>> = Rc::new(RefCell::new(None));
        let slot_for_rows = Rc::clone(&slot);

        let reload: ReloadCallback = Rc::new(move || {
            clear(&saved_list);

            for device in saved_devices::list() {
                let row = adw::ActionRow::builder()
                    .title(&device.name)
                    .subtitle(&device.address)
                    .build();
                row.set_activatable(false);

                let connect = gtk::Button::with_label(&gettext("Connect"));
                connect.set_valign(gtk::Align::Center);
                let connect_banner = banner.clone();
                let connect_address = device.address.clone();
                let connect_toolchain = toolchain.clone();
                connect.connect_clicked(move |_| {
                    let Some(toolchain) = connect_toolchain.clone() else {
                        connect_banner.set_title(&gettext("adb was not found"));
                        connect_banner.set_revealed(true);
                        return;
                    };
                    let banner = connect_banner.clone();
                    let address = connect_address.clone();
                    glib::spawn_future_local(async move {
                        let result =
                            gio::spawn_blocking(move || wireless::connect(&toolchain, &address))
                                .await;
                        show_result(&banner, result);
                    });
                });

                let forget = gtk::Button::with_label(&gettext("Forget"));
                forget.set_valign(gtk::Align::Center);
                forget.add_css_class("flat");
                let forget_name = device.name.clone();
                let forget_banner = banner.clone();
                let slot = Rc::clone(&slot_for_rows);
                forget.connect_clicked(move |_| match saved_devices::remove(&forget_name) {
                    Ok(()) => {
                        if let Some(reload) = slot.borrow().as_ref() {
                            reload();
                        }
                        forget_banner.set_title(&gettext("Saved device removed"));
                        forget_banner.set_revealed(true);
                    }
                    Err(err) => {
                        forget_banner.set_title(&err);
                        forget_banner.set_revealed(true);
                    }
                });

                row.add_suffix(&connect);
                row.add_suffix(&forget);
                saved_list.append(&row);
            }
        });

        *slot.borrow_mut() = Some(Rc::clone(&reload));
        reload
    };

    let address_for_save = address.clone();
    let name_for_save = saved_name.clone();
    let banner_for_save = banner.clone();
    let reload_for_save = Rc::clone(&reload_saved);
    save_saved.connect_clicked(move |_| {
        let name = name_for_save.text().trim().to_owned();
        let address = address_for_save.text().trim().to_owned();
        if name.is_empty() || address.is_empty() {
            banner_for_save.set_title(&gettext("Enter the name and the address first"));
            banner_for_save.set_revealed(true);
            return;
        }

        match saved_devices::save(&SavedDevice { name, address }) {
            Ok(()) => {
                reload_for_save();
                banner_for_save.set_title(&gettext("Saved device"));
                banner_for_save.set_revealed(true);
            }
            Err(err) => {
                banner_for_save.set_title(&err);
                banner_for_save.set_revealed(true);
            }
        }
    });

    let switch_button = gtk::Button::with_label(&gettext("Switch USB device to wireless"));
    switch_button.set_sensitive(false);
    let switch_box = gtk::Box::new(gtk::Orientation::Horizontal, 0);
    switch_box.set_margin_top(6);
    switch_box.set_margin_bottom(6);
    switch_box.set_margin_start(6);
    switch_box.set_margin_end(6);
    switch_box.set_halign(gtk::Align::Start);
    switch_box.append(&switch_button);

    let usb_group = adw::PreferencesGroup::builder()
        .title(gettext("USB device"))
        .build();
    usb_group.add(&switch_box);
    if let Some(device) = current
        .as_ref()
        .filter(|device| device.state == DeviceState::Ready && device.is_usb())
    {
        switch_button.set_label(&format!(
            "{} {}",
            gettext("Switch to wireless:"),
            device.name()
        ));
        switch_button.set_sensitive(toolchain.is_some());
    }
    page.add(&usb_group);

    let toolbar = adw::ToolbarView::new();
    toolbar.add_top_bar(&header);
    toolbar.add_top_bar(&banner);
    toolbar.set_content(Some(&page));
    dialog.set_child(Some(&toolbar));

    let toolchain_for_refresh = toolchain.clone();
    let refresh: Rc<dyn Fn()> = {
        let discovered = discovered.clone();
        let banner = banner.clone();
        let address = address.clone();
        let code = code.clone();
        Rc::new(move || {
            let Some(toolchain) = toolchain_for_refresh.clone() else {
                banner.set_title(&gettext("adb was not found"));
                banner.set_revealed(true);
                return;
            };
            banner.set_revealed(false);
            clear(&discovered);

            let discovered = discovered.clone();
            let banner = banner.clone();
            let address = address.clone();
            let code = code.clone();
            glib::spawn_future_local(async move {
                let toolchain_for_rows = toolchain.clone();
                let result = gio::spawn_blocking(move || wireless::mdns_services(&toolchain)).await;
                match result {
                    Ok(Ok(services)) if !services.is_empty() => {
                        for service in services {
                            discovered.append(&service_row(
                                service,
                                &address,
                                &code,
                                &banner,
                                Some(toolchain_for_rows.clone()),
                            ));
                        }
                    }
                    Ok(Ok(_)) => discovered.append(&empty_row()),
                    Ok(Err(err)) => {
                        discovered.append(&empty_row());
                        banner.set_title(&err);
                        banner.set_revealed(true);
                    }
                    Err(_) => {
                        discovered.append(&empty_row());
                        banner.set_title(&gettext("Device discovery failed"));
                        banner.set_revealed(true);
                    }
                }
            });
        })
    };

    refresh_button.connect_clicked({
        let refresh = Rc::clone(&refresh);
        move |_| refresh()
    });

    let toolchain_for_connect = toolchain.clone();
    let banner_for_connect = banner.clone();
    let address_for_connect = address.clone();
    connect_button.connect_clicked(move |_| {
        let value = address_for_connect.text().trim().to_owned();
        if value.is_empty() {
            banner_for_connect.set_title(&gettext("Enter an IP address and port"));
            banner_for_connect.set_revealed(true);
            return;
        }
        let Some(toolchain) = toolchain_for_connect.clone() else {
            return;
        };
        let banner = banner_for_connect.clone();
        glib::spawn_future_local(async move {
            let result = gio::spawn_blocking(move || wireless::connect(&toolchain, &value)).await;
            show_result(&banner, result);
        });
    });

    let toolchain_for_pair = toolchain.clone();
    let banner_for_pair = banner.clone();
    let address_for_pair = address.clone();
    pair_button.connect_clicked(move |_| {
        let value = address_for_pair.text().trim().to_owned();
        let pairing_code = code.text().trim().to_owned();
        if value.is_empty() || pairing_code.is_empty() {
            banner_for_pair.set_title(&gettext("Enter the address and the pairing code"));
            banner_for_pair.set_revealed(true);
            return;
        }
        let Some(toolchain) = toolchain_for_pair.clone() else {
            return;
        };
        let banner = banner_for_pair.clone();
        glib::spawn_future_local(async move {
            let result =
                gio::spawn_blocking(move || wireless::pair(&toolchain, &value, &pairing_code))
                    .await;
            show_result(&banner, result);
        });
    });

    let toolchain_for_switch = toolchain.clone();
    let banner_for_switch = banner.clone();
    if let Some(device) = current.filter(|device| device.is_usb()) {
        let serial = device.serial.clone();
        switch_button.connect_clicked(move |_| {
            let Some(toolchain) = toolchain_for_switch.clone() else {
                return;
            };
            let serial = serial.clone();
            let banner = banner_for_switch.clone();
            banner.set_revealed(false);
            glib::spawn_future_local(async move {
                let result =
                    gio::spawn_blocking(move || switch_to_wireless(&toolchain, &serial)).await;
                show_result(&banner, result);
            });
        });
    }

    dialog.present(Some(parent));
    refresh();
    reload_saved();
}

fn service_row(
    service: MdnsService,
    address: &adw::EntryRow,
    code: &adw::EntryRow,
    banner: &adw::Banner,
    toolchain: Option<Toolchain>,
) -> adw::ActionRow {
    let title = match service.kind {
        ServiceKind::Pairing => format!("{} {}", gettext("Pair with"), service.name),
        ServiceKind::Connect => format!("{} {}", gettext("Connect to"), service.name),
        ServiceKind::Other => service.name.clone(),
    };
    let row = adw::ActionRow::builder()
        .title(title)
        .subtitle(&service.address)
        .build();
    row.set_activatable(false);

    match service.kind {
        ServiceKind::Pairing => {
            let button = gtk::Button::with_label(&gettext("Use"));
            button.set_valign(gtk::Align::Center);
            let address = address.clone();
            let code = code.clone();
            let banner = banner.clone();
            let value = service.address.clone();
            button.connect_clicked(move |_| {
                address.set_text(&value);
                code.grab_focus();
                banner.set_title(&gettext(
                    "Enter the pairing code shown on the phone, then Pair",
                ));
                banner.set_revealed(true);
            });
            row.add_suffix(&button);
        }
        ServiceKind::Connect => {
            let button = gtk::Button::with_label(&gettext("Connect"));
            button.set_valign(gtk::Align::Center);
            let banner = banner.clone();
            let value = service.address.clone();
            let toolchain = toolchain.clone();
            button.connect_clicked(move |_| {
                let Some(toolchain) = toolchain.clone() else {
                    banner.set_title(&gettext("adb was not found"));
                    banner.set_revealed(true);
                    return;
                };
                let banner = banner.clone();
                let value = value.clone();
                glib::spawn_future_local(async move {
                    let result =
                        gio::spawn_blocking(move || wireless::connect(&toolchain, &value)).await;
                    show_result(&banner, result);
                });
            });
            row.add_suffix(&button);
        }
        ServiceKind::Other => {}
    }

    row
}

fn empty_row() -> adw::ActionRow {
    adw::ActionRow::builder()
        .title(gettext("No wireless devices found"))
        .subtitle(gettext("Check Wireless debugging and the network"))
        .build()
}

fn hint(text: &str) -> gtk::Label {
    let label = gtk::Label::builder()
        .label(text)
        .xalign(0.0)
        .wrap(true)
        .margin_top(6)
        .margin_bottom(6)
        .margin_start(12)
        .margin_end(12)
        .build();
    label.add_css_class("dim-label");
    label
}

fn clear(list: &gtk::ListBox) {
    while let Some(row) = list.row_at_index(0) {
        list.remove(&row);
    }
}

fn show_result<T>(
    banner: &adw::Banner,
    result: Result<Result<T, String>, Box<dyn std::any::Any + Send>>,
) {
    match result {
        Ok(Ok(_)) => {
            banner.set_title(&gettext("Done; the device list refreshes automatically"));
            banner.set_revealed(true);
        }
        Ok(Err(err)) => {
            banner.set_title(&err);
            banner.set_revealed(true);
        }
        Err(_) => {
            banner.set_title(&gettext("The wireless command stopped unexpectedly"));
            banner.set_revealed(true);
        }
    }
}

fn switch_to_wireless(toolchain: &Toolchain, serial: &str) -> Result<String, String> {
    let ip = wireless::device_ip(toolchain, serial)
        .ok_or_else(|| "The phone did not report an IP address".to_owned())?;
    wireless::enable_tcpip(toolchain, serial, 5555)?;
    std::thread::sleep(std::time::Duration::from_millis(800));
    wireless::connect(toolchain, &format!("{ip}:5555"))
}
