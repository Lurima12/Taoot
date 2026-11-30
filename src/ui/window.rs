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
use crate::ui::device_switcher::DeviceSwitcher;
use crate::ui::sidebar::Sidebar;

pub fn new(app: &adw::Application) -> adw::ApplicationWindow {
    let settings = gio::Settings::new(config::APP_ID);

    let window = adw::ApplicationWindow::builder()
        .application(app)
        .title(config::APP_NAME)
        .default_width(settings.int("window-width"))
        .default_height(settings.int("window-height"))
        .build();

    let toolchain = Toolchain::locate();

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

    let switcher = DeviceSwitcher::new();
    let sidebar = Sidebar::new(&settings, toolchain.as_ref().ok().cloned());

    let stack_for_selection = stack.clone();
    let device_page_for_selection = device_page.clone();
    let devices_for_selection = Rc::clone(&devices);
    let sidebar_for_selection = sidebar.clone();
    switcher.connect_selected(move |serial| {
        let device = serial.as_deref().and_then(|serial| {
            devices_for_selection
                .borrow()
                .iter()
                .find(|device| device.serial == serial)
                .cloned()
        });

        sidebar_for_selection.show(device);
        show_selected(
            &stack_for_selection,
            &device_page_for_selection,
            &devices_for_selection.borrow(),
            serial.as_deref(),
        );
    });

    let (sender, receiver) = async_channel::unbounded::<DeviceEvent>();

    match toolchain {
        Ok(toolchain) => {
            let monitor = adb::watch(toolchain, sender);

            let switcher_for_updates = switcher.clone();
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
                            switcher_for_updates.update(&listed);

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
    header.pack_start(switcher.widget());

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

    let split = adw::OverlaySplitView::builder()
        .sidebar(sidebar.widget())
        .content(&stack)
        .min_sidebar_width(260.0)
        .max_sidebar_width(320.0)
        .show_sidebar(settings.boolean("sidebar-visible"))
        .build();

    sidebar_button.set_active(split.shows_sidebar());
    sidebar_button
        .bind_property("active", &split, "show-sidebar")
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

    // Below 550 sp the sidebar would squeeze the content: collapse it into an
    // overlay (AdwOverlaySplitView does not collapse on its own) and keep only
    // the device icon in the header. Unapplying the breakpoint restores both.
    let narrow = adw::Breakpoint::new(adw::BreakpointCondition::new_length(
        adw::BreakpointConditionLengthType::MaxWidth,
        550.0,
        adw::LengthUnit::Sp,
    ));
    let collapsed = glib::Value::from(true);
    narrow.add_setter(&split, "collapsed", Some(&collapsed));
    let hidden = glib::Value::from(false);
    narrow.add_setter(switcher.label_widget(), "visible", Some(&hidden));
    window.add_breakpoint(narrow);

    let settings_for_close = settings.clone();
    let split_for_close = split.clone();
    window.connect_close_request(move |window| {
        // Skip the value the breakpoint forced while the window was narrow.
        if !split_for_close.is_collapsed() {
            let _ =
                settings_for_close.set_boolean("sidebar-visible", split_for_close.shows_sidebar());
        }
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
        gettext("Wi-Fi")
    };

    match &device.state {
        DeviceState::Ready => {
            device_page.set_title(&device.name());
            device_page.set_description(Some(&format!(
                "{connection} · {}\n{}",
                device.serial,
                gettext(
                    "Device details are in the sidebar. Mirroring arrives in the next milestone."
                ),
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
