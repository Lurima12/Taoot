// SPDX-License-Identifier: GPL-3.0-or-later

use std::cell::RefCell;
use std::rc::Rc;

use adw::prelude::*;
use gettextrs::gettext;
use gtk::gio;
use gtk::glib;

use crate::config;
use crate::core::adb::{self, Device, DeviceEvent, DeviceState};
use crate::core::toolchain::Toolchain;
use crate::ui::devices::DeviceList;

pub fn new(app: &adw::Application) -> adw::ApplicationWindow {
    let settings = gio::Settings::new(config::APP_ID);

    let window = adw::ApplicationWindow::builder()
        .application(app)
        .title(config::APP_NAME)
        .default_width(settings.int("window-width"))
        .default_height(settings.int("window-height"))
        .build();

    let device_list = DeviceList::new();
    let devices = Rc::new(RefCell::new(Vec::<Device>::new()));

    let stack = gtk::Stack::builder()
        .transition_type(gtk::StackTransitionType::Crossfade)
        .build();

    let loading_page = adw::StatusPage::builder()
        .title(gettext("Looking for devices…"))
        .build();
    let spinner = gtk::Spinner::builder()
        .spinning(true)
        .width_request(32)
        .height_request(32)
        .build();
    loading_page.set_child(Some(&spinner));
    stack.add_named(&loading_page, Some("loading"));

    let empty_page = adw::StatusPage::builder()
        .icon_name("phone-symbolic")
        .title(gettext("Connect your phone"))
        .description(gettext(
            "Plug in a phone with a USB cable, then:\n\n\
             1. Open Settings → About phone and tap Build number seven times \
             to enable Developer options.\n\
             2. Turn on USB debugging in Developer options.\n\
             3. Accept the debugging prompt on the phone.",
        ))
        .build();
    stack.add_named(&empty_page, Some("empty"));

    let device_page = adw::StatusPage::builder()
        .icon_name("phone-symbolic")
        .build();
    stack.add_named(&device_page, Some("device"));

    let unauthorized_page = adw::StatusPage::builder()
        .icon_name("dialog-warning-symbolic")
        .title(gettext("Allow USB debugging"))
        .description(gettext(
            "Unlock the phone and tap Allow on the USB debugging prompt. \
             If no prompt appears, unplug and reconnect the cable.",
        ))
        .build();
    stack.add_named(&unauthorized_page, Some("unauthorized"));

    let offline_page = adw::StatusPage::builder()
        .icon_name("dialog-warning-symbolic")
        .title(gettext("Device offline"))
        .description(gettext(
            "The phone stopped responding. Reconnect the cable or restart the adb server.",
        ))
        .build();
    stack.add_named(&offline_page, Some("offline"));

    let error_page = adw::StatusPage::builder()
        .icon_name("dialog-error-symbolic")
        .title(gettext("Device discovery failed"))
        .build();
    stack.add_named(&error_page, Some("error"));

    stack.set_visible_child_name("loading");

    let stack_for_selection = stack.clone();
    let device_page_for_selection = device_page.clone();
    let devices_for_selection = Rc::clone(&devices);
    device_list.connect_selected(move |serial| {
        show_selected(
            &stack_for_selection,
            &device_page_for_selection,
            &devices_for_selection.borrow(),
            serial.as_deref(),
        );
    });

    let (sender, receiver) = async_channel::unbounded::<DeviceEvent>();

    match Toolchain::locate() {
        Ok(toolchain) => {
            let monitor = adb::watch(toolchain, sender);

            let device_list_for_updates = device_list.clone();
            let devices_for_updates = Rc::clone(&devices);
            let stack_for_updates = stack.clone();
            let error_page_for_updates = error_page.clone();

            glib::spawn_future_local(async move {
                // Dropping the monitor stops `adb track-devices`.
                let _monitor = monitor;

                while let Ok(event) = receiver.recv().await {
                    match event {
                        DeviceEvent::Listed(listed) => {
                            *devices_for_updates.borrow_mut() = listed.clone();
                            device_list_for_updates.set_devices(&listed);

                            if listed.is_empty() {
                                stack_for_updates.set_visible_child_name("empty");
                            }
                        }
                        DeviceEvent::Failed(message) => {
                            error_page_for_updates.set_description(Some(&message));
                            stack_for_updates.set_visible_child_name("error");
                        }
                    }
                }
            });
        }
        Err(err) => {
            error_page.set_description(Some(&err.to_string()));
            stack.set_visible_child_name("error");
        }
    }

    let header = adw::HeaderBar::new();

    let sidebar_button = gtk::ToggleButton::builder()
        .icon_name("sidebar-show-symbolic")
        .tooltip_text(gettext("Show Sidebar"))
        .build();
    header.pack_start(&sidebar_button);

    header.set_title_widget(Some(&adw::WindowTitle::new(config::APP_NAME, "")));

    let menu = gio::Menu::new();
    menu.append(Some(&gettext("Toolchain…")), Some("app.toolchain"));
    menu.append(Some(&gettext("About Tumbu")), Some("app.about"));

    let menu_button = gtk::MenuButton::builder()
        .icon_name("open-menu-symbolic")
        .menu_model(&menu)
        .tooltip_text(gettext("Main Menu"))
        .build();
    header.pack_end(&menu_button);

    let sidebar = gtk::Box::new(gtk::Orientation::Vertical, 0);
    sidebar.add_css_class("background");

    let sidebar_title = gtk::Label::builder()
        .label(gettext("Devices"))
        .xalign(0.0)
        .margin_top(12)
        .margin_bottom(6)
        .margin_start(18)
        .margin_end(12)
        .build();
    sidebar_title.add_css_class("heading");
    sidebar.append(&sidebar_title);

    let scrolled = gtk::ScrolledWindow::builder()
        .hscrollbar_policy(gtk::PolicyType::Never)
        .vexpand(true)
        .child(device_list.widget())
        .build();
    sidebar.append(&scrolled);

    let add_device = adw::ActionRow::builder()
        .title(gettext("Add device"))
        .subtitle(gettext("Wireless pairing arrives in a later milestone"))
        .build();
    add_device.add_prefix(&gtk::Image::from_icon_name("list-add-symbolic"));
    add_device.set_sensitive(false);

    let add_list = gtk::ListBox::builder()
        .selection_mode(gtk::SelectionMode::None)
        .margin_bottom(6)
        .build();
    add_list.add_css_class("navigation-sidebar");
    add_list.append(&add_device);
    sidebar.append(&add_list);

    let split = adw::OverlaySplitView::builder()
        .sidebar(&sidebar)
        .content(&stack)
        .min_sidebar_width(260.0)
        .max_sidebar_width(320.0)
        .build();

    sidebar_button
        .bind_property("active", &split, "show-sidebar")
        .sync_create()
        .bidirectional()
        .build();

    let toggle_sidebar = gio::SimpleAction::new("toggle-sidebar", None);
    let split_for_toggle = split.clone();
    toggle_sidebar.connect_activate(move |_, _| {
        split_for_toggle.set_show_sidebar(!split_for_toggle.shows_sidebar());
    });
    window.add_action(&toggle_sidebar);
    app.set_accels_for_action("win.toggle-sidebar", &["F9"]);

    let toolbar = adw::ToolbarView::new();
    toolbar.add_top_bar(&header);
    toolbar.set_content(Some(&split));
    window.set_content(Some(&toolbar));

    let settings_for_close = settings.clone();
    window.connect_close_request(move |window| {
        let _ = settings_for_close.set_int("window-width", window.width());
        let _ = settings_for_close.set_int("window-height", window.height());
        glib::Propagation::Proceed
    });

    window
}

fn show_selected(
    stack: &gtk::Stack,
    device_page: &adw::StatusPage,
    devices: &[Device],
    serial: Option<&str>,
) {
    let Some(device) = serial.and_then(|serial| devices.iter().find(|d| d.serial == serial)) else {
        stack.set_visible_child_name("empty");
        return;
    };

    let connection = if device.is_usb() {
        gettext("USB")
    } else {
        gettext("Network")
    };

    match &device.state {
        DeviceState::Ready => {
            device_page.set_title(&device.name());
            device_page.set_description(Some(&format!(
                "{connection} · {}\n{}",
                device.serial,
                gettext("Device details arrive in the next milestone."),
            )));
            stack.set_visible_child_name("device");
        }
        DeviceState::Unauthorized => stack.set_visible_child_name("unauthorized"),
        DeviceState::Offline => stack.set_visible_child_name("offline"),
        DeviceState::Other(raw) => {
            device_page.set_title(&device.name());
            device_page.set_description(Some(&format!("{connection} · {}\n{raw}", device.serial)));
            stack.set_visible_child_name("device");
        }
    }
}
