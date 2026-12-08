// SPDX-License-Identifier: GPL-3.0-or-later

use std::cell::{Cell, RefCell};
use std::path::PathBuf;
use std::rc::Rc;

use adw::prelude::*;
use gettextrs::gettext;
use gtk::gdk;
use gtk::gio;
use gtk::glib;

use crate::config;
use crate::core::adb::{self, Device, DeviceEvent, DeviceState};
use crate::core::commands::Commands;
use crate::core::session::Session;
use crate::core::toolchain::Toolchain;
use crate::ui::device_switcher::DeviceSwitcher;
use crate::ui::dialogs::{
    add_device, commands as commands_dialog, device_details, plugins, remote_input, shortcuts,
    transfers,
};
use crate::ui::pages::logs::LogsPage;
use crate::ui::pages::mirror::MirrorPage;
use crate::ui::pages::phone::PhonePage;
use crate::ui::pages::terminal::TerminalPage;
use crate::ui::sidebar::{Sidebar, SidebarCallbacks};
use crate::ui::state::SharedState;
use crate::ui::widgets::device_mockup::TransferStatus;

pub fn new(app: &adw::Application) -> adw::ApplicationWindow {
    let settings = gio::Settings::new(config::APP_ID);

    let window = adw::ApplicationWindow::builder()
        .application(app)
        .title(config::APP_NAME)
        .default_width(settings.int("window-width"))
        .default_height(settings.int("window-height"))
        .build();

    let toolchain = Toolchain::locate();
    let toolchain_for_ui = toolchain.as_ref().ok().cloned();

    let devices = Rc::new(RefCell::new(Vec::<Device>::new()));
    let current = Rc::new(RefCell::new(None::<Device>));
    let state = SharedState::new();
    let info = Rc::clone(&state.info);
    let plugins = Rc::clone(&state.plugins);
    let commands: Rc<RefCell<Commands>> = Rc::new(RefCell::new(Commands::load()));
    let (session, session_receiver) = Session::new();
    let toast = adw::ToastOverlay::new();

    // CR-16: the transfer queue closes on Start; the sidebar mockup shows the
    // phase, and "Show transfers" re-presents the same dialog for Retry/details.
    let active_transfers: Rc<RefCell<Option<adw::Dialog>>> = Rc::new(RefCell::new(None));
    let sidebar_slot: Rc<RefCell<Option<Sidebar>>> = Rc::new(RefCell::new(None));

    let on_transfer_status: Rc<dyn Fn(TransferStatus)> = {
        let slot = Rc::clone(&sidebar_slot);
        Rc::new(move |status| {
            if let Some(sidebar) = slot.borrow().as_ref() {
                sidebar.set_transfer_status(status);
            }
        })
    };

    let on_show_transfers: Rc<dyn Fn()> = {
        let window = window.downgrade();
        let active = Rc::clone(&active_transfers);
        Rc::new(move || {
            let Some(window) = window.upgrade() else {
                return;
            };
            if let Some(dialog) = active.borrow().as_ref() {
                dialog.present(Some(&window));
            }
        })
    };

    let on_add: Rc<dyn Fn()> = {
        let window_weak = window.downgrade();
        let toolchain = toolchain_for_ui.clone();
        let current = Rc::clone(&current);
        Rc::new(move || {
            let Some(window) = window_weak.upgrade() else {
                return;
            };
            add_device::present(&window, toolchain.clone(), current.borrow().clone());
        })
    };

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
             1. Settings → About phone → tap Build number 7x to enable Developer options.\n\
             2. Turn on USB debugging in Developer options.\n\
             3. Accept the debugging prompt on the phone.",
        ))
        .build();
    stack.add_named(&empty_page, Some("empty"));

    let add_button = gtk::Button::with_label(&gettext("Add device"));
    add_button.add_css_class("suggested-action");
    add_button.set_halign(gtk::Align::Center);
    let on_add_for_button = Rc::clone(&on_add);
    add_button.connect_clicked(move |_| on_add_for_button());
    empty_page.set_child(Some(&add_button));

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

    let logs = LogsPage::new();
    let mirror = MirrorPage::new(
        Rc::clone(&current),
        Rc::clone(&info),
        toolchain_for_ui.clone(),
        session.clone(),
        logs.clone(),
    );
    let terminal = TerminalPage::new(toolchain_for_ui.clone(), Rc::clone(&current));
    let phone = PhonePage::new(Rc::clone(&current), state.clone());

    let view_stack = adw::ViewStack::new();
    view_stack.add_titled_with_icon(
        mirror.widget(),
        Some("mirror"),
        &gettext("Mirror"),
        "video-display-symbolic",
    );
    view_stack.add_titled_with_icon(
        phone.widget(),
        Some("phone"),
        &gettext("Phone"),
        "phone-symbolic",
    );
    view_stack.add_titled_with_icon(
        terminal.widget(),
        Some("terminal"),
        &gettext("Terminal"),
        "utilities-terminal-symbolic",
    );
    view_stack.add_titled_with_icon(
        logs.widget(),
        Some("logs"),
        &gettext("Logs"),
        "text-x-generic-symbolic",
    );
    stack.add_named(&view_stack, Some("main"));

    let view_switcher = adw::ViewSwitcher::builder()
        .stack(&view_stack)
        .policy(adw::ViewSwitcherPolicy::Wide)
        .build();

    let title_stack = gtk::Stack::new();
    title_stack.add_named(&adw::WindowTitle::new(config::APP_NAME, ""), Some("title"));
    title_stack.add_named(&view_switcher, Some("switcher"));
    title_stack.set_visible_child_name("title");

    // In a narrow window the header switcher folds to icons only; a labeled
    // bar at the bottom keeps the tab names readable instead.
    let narrow = Rc::new(Cell::new(false));
    let narrow_tabs = gtk::Box::new(gtk::Orientation::Horizontal, 0);
    narrow_tabs.set_homogeneous(true);
    narrow_tabs.set_margin_top(4);
    narrow_tabs.set_margin_bottom(4);
    narrow_tabs.set_margin_start(6);
    narrow_tabs.set_margin_end(6);
    narrow_tabs.set_visible(false);
    let tab_names = ["mirror", "phone", "terminal", "logs"];
    let tab_labels = [
        gettext("Mirror"),
        gettext("Phone"),
        gettext("Terminal"),
        gettext("Logs"),
    ];
    let tab_icons = [
        "video-display-symbolic",
        "phone-symbolic",
        "utilities-terminal-symbolic",
        "text-x-generic-symbolic",
    ];
    let mut tab_buttons: Vec<gtk::ToggleButton> = Vec::new();
    for index in 0..tab_names.len() {
        let content = gtk::Box::new(gtk::Orientation::Vertical, 2);
        content.set_halign(gtk::Align::Center);
        let icon = gtk::Image::from_icon_name(tab_icons[index]);
        icon.set_pixel_size(16);
        let label = gtk::Label::new(Some(&tab_labels[index]));
        label.add_css_class("caption");
        content.append(&icon);
        content.append(&label);
        let button = gtk::ToggleButton::builder().child(&content).build();
        button.add_css_class("flat");
        button.set_hexpand(true);
        button.set_tooltip_text(Some(&tab_labels[index]));
        if let Some(first) = tab_buttons.first() {
            button.set_group(Some(first));
        }
        tab_buttons.push(button);
    }
    for (index, name) in tab_names.iter().enumerate() {
        let button = tab_buttons[index].clone();
        let view_stack = view_stack.clone();
        let name = (*name).to_owned();
        button.connect_clicked(move |_| {
            view_stack.set_visible_child_name(&name);
        });
    }
    {
        let buttons = tab_buttons.clone();
        let names: Vec<String> = tab_names.iter().map(|name| (*name).to_owned()).collect();
        view_stack.connect_notify_local(Some("visible-child-name"), move |stack, _| {
            let current = stack.visible_child_name().map(|name| name.to_string());
            for (button, name) in buttons.iter().zip(&names) {
                button.set_active(current.as_deref() == Some(name.as_str()));
            }
        });
    }
    if let Some(first) = tab_buttons.first() {
        first.set_active(true);
    }
    for button in &tab_buttons {
        narrow_tabs.append(button);
    }

    let switcher = DeviceSwitcher::new();
    switcher.connect_add_device({
        let on_add = Rc::clone(&on_add);
        move || on_add()
    });

    let mirror_for_info = mirror.clone();
    let on_info: Rc<dyn Fn()> = Rc::new(move || mirror_for_info.refresh());

    let on_details: Rc<dyn Fn()> = {
        let window_for_details = window.downgrade();
        let current_for_details = Rc::clone(&current);
        let toolchain_for_details = toolchain_for_ui.clone();
        let info_for_details = Rc::clone(&info);
        let on_info_for_details = Rc::clone(&on_info);

        Rc::new(move || {
            let Some(device) = current_for_details
                .borrow()
                .clone()
                .filter(|device| device.state == DeviceState::Ready)
            else {
                return;
            };
            let Some(window) = window_for_details.upgrade() else {
                return;
            };

            device_details::present(
                &window,
                device,
                toolchain_for_details.clone(),
                Rc::clone(&info_for_details),
                Rc::clone(&on_info_for_details),
            );
        })
    };

    let toolchain_for_drop = toolchain_for_ui.clone();

    let send_paths: Rc<dyn Fn(Vec<PathBuf>)> = {
        let window = window.downgrade();
        let current = Rc::clone(&current);
        let toolchain = toolchain_for_drop.clone();
        let toast = toast.clone();
        let active = Rc::clone(&active_transfers);
        let on_status = Rc::clone(&on_transfer_status);
        let phone = phone.clone();

        Rc::new(move |paths| {
            if paths.is_empty() {
                return;
            }
            let device = current
                .borrow()
                .clone()
                .filter(|device| device.state == DeviceState::Ready);
            let link = phone.link();
            if device.is_none() && !link.as_ref().is_some_and(|link| link.connected()) {
                toast.add_toast(adw::Toast::new(&gettext("Connect a phone first")));
                return;
            }
            let Some(window) = window.upgrade() else {
                return;
            };
            if let Some(dialog) = transfers::present(
                &window,
                toolchain.clone(),
                device,
                link,
                paths,
                Rc::clone(&on_status),
            ) {
                *active.borrow_mut() = Some(dialog);
            }
        })
    };

    let on_send_files: Rc<dyn Fn()> = {
        let window = window.downgrade();
        let send = Rc::clone(&send_paths);
        Rc::new(move || {
            if let Some(window) = window.upgrade() {
                choose_files(&window, false, Rc::clone(&send));
            }
        })
    };

    let on_install_apks: Rc<dyn Fn()> = {
        let window = window.downgrade();
        let send = Rc::clone(&send_paths);
        Rc::new(move || {
            if let Some(window) = window.upgrade() {
                choose_files(&window, true, Rc::clone(&send));
            }
        })
    };

    let phone_for_live = phone.clone();
    let on_live: Rc<dyn Fn()> = Rc::new(move || phone_for_live.refresh());

    let sidebar = Sidebar::new(
        switcher.widget(),
        toolchain_for_ui.clone(),
        state.clone(),
        SidebarCallbacks {
            on_info: Rc::clone(&on_info),
            on_live: Rc::clone(&on_live),
            on_details: Rc::clone(&on_details),
            on_show_transfers: Rc::clone(&on_show_transfers),
            on_send_files,
            on_install_apks,
        },
    );

    *sidebar_slot.borrow_mut() = Some(sidebar.clone());

    let stack_for_selection = stack.clone();
    let title_for_selection = title_stack.clone();
    let devices_for_selection = Rc::clone(&devices);
    let current_for_selection = Rc::clone(&current);
    let sidebar_for_selection = sidebar.clone();
    let mirror_for_selection = mirror.clone();
    let narrow_for_selection = Rc::clone(&narrow);
    let phone_for_selection = phone.clone();
    switcher.connect_selected(move |serial| {
        let device = serial.as_deref().and_then(|serial| {
            devices_for_selection
                .borrow()
                .iter()
                .find(|device| device.serial == serial)
                .cloned()
        });

        *current_for_selection.borrow_mut() = device.clone();
        sidebar_for_selection.show(device);
        phone_for_selection.refresh();
        mirror_for_selection.refresh();
        show_selected(
            &stack_for_selection,
            &title_for_selection,
            &devices_for_selection.borrow(),
            serial.as_deref(),
            &narrow_for_selection,
        );
    });

    let logs_for_events = logs.clone();
    let mirror_for_events = mirror.clone();
    glib::spawn_future_local(async move {
        while let Ok(event) = session_receiver.recv().await {
            let exited = logs_for_events.append_event(&event);
            if exited {
                mirror_for_events.set_running(false);
                mirror_for_events.set_status(&gettext("Not running"));
            }
        }
    });

    let header = adw::HeaderBar::new();

    let sidebar_button = gtk::ToggleButton::builder()
        .icon_name("sidebar-show-symbolic")
        .tooltip_text(gettext("Show Sidebar"))
        .build();
    header.pack_start(&sidebar_button);

    header.set_title_widget(Some(&title_stack));

    let menu = gio::Menu::new();
    menu.append(Some(&gettext("Shortcuts")), Some("app.shortcuts"));
    menu.append(Some(&gettext("Toolchain")), Some("app.toolchain"));
    menu.append(Some(&gettext("Commands")), Some("app.commands"));
    menu.append(Some(&gettext("Remote input")), Some("app.remote-input"));
    menu.append(Some(&gettext("Plugins & Advanced")), Some("app.plugins"));
    menu.append(Some(&gettext("About Tumbu")), Some("app.about"));

    let shortcuts_action = gio::SimpleAction::new("shortcuts", None);
    let window_for_shortcuts = window.downgrade();
    shortcuts_action.connect_activate(move |_, _| {
        if let Some(window) = window_for_shortcuts.upgrade() {
            shortcuts::present(&window);
        }
    });
    if app.lookup_action("shortcuts").is_none() {
        app.add_action(&shortcuts_action);
    }

    let commands_action = gio::SimpleAction::new("commands", None);
    {
        let window = window.downgrade();
        let commands = Rc::clone(&commands);
        let plugins = Rc::clone(&plugins);
        let toolchain = toolchain_for_ui.clone();
        let current = Rc::clone(&current);
        let phone = phone.clone();
        commands_action.connect_activate(move |_, _| {
            let Some(window) = window.upgrade() else {
                return;
            };
            let toolchain = toolchain.clone();
            let current = Rc::clone(&current);
            let target: Rc<dyn Fn() -> Option<(Toolchain, String)>> = Rc::new(move || {
                let toolchain = toolchain.clone()?;
                let serial = current.borrow().as_ref()?.serial.clone();
                Some((toolchain, serial))
            });
            let phone = phone.clone();
            let on_offered_changed: Rc<dyn Fn()> = Rc::new(move || phone.publish_commands());
            commands_dialog::present(
                &window,
                Rc::clone(&commands),
                Rc::clone(&plugins),
                target,
                on_offered_changed,
            );
        });
    }
    if app.lookup_action("commands").is_none() {
        app.add_action(&commands_action);
    }

    let remote_action = gio::SimpleAction::new("remote-input", None);
    {
        let window = window.downgrade();
        remote_action.connect_activate(move |_, _| {
            let Some(window) = window.upgrade() else {
                return;
            };
            remote_input::present(&window);
        });
    }
    if app.lookup_action("remote-input").is_none() {
        app.add_action(&remote_action);
    }

    let plugins_action = gio::SimpleAction::new("plugins", None);
    {
        let window = window.downgrade();
        let plugins = Rc::clone(&plugins);
        let sidebar = sidebar.clone();
        let phone = phone.clone();
        plugins_action.connect_activate(move |_, _| {
            let Some(window) = window.upgrade() else {
                return;
            };
            let sidebar = sidebar.clone();
            let phone = phone.clone();
            let on_changed: Rc<dyn Fn()> = Rc::new(move || {
                sidebar.refresh_plugins();
                phone.refresh();
            });
            plugins::present(&window, Rc::clone(&plugins), on_changed);
        });
    }
    if app.lookup_action("plugins").is_none() {
        app.add_action(&plugins_action);
    }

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

    // Opening the link page from a notification or a script must land on the
    // page itself, not on whatever tab happened to be visible.
    let open_link = gio::SimpleAction::new("open-link", None);
    {
        let stack = stack.clone();
        let view_stack = view_stack.clone();
        let phone = phone.clone();
        open_link.connect_activate(move |_, _| {
            // The link page works before adb sees a phone, so leave the
            // connection placeholder for the Phone tab.
            stack.set_visible_child_name("main");
            view_stack.set_visible_child_name("phone");
            phone.show_link();
        });
    }
    window.add_action(&open_link);
    app.set_accels_for_action("win.open-link", &["<Control><Shift>L"]);

    let toolbar = adw::ToolbarView::new();
    toolbar.add_top_bar(&header);
    toolbar.set_content(Some(&split));

    // Two breakpoints: below 550 sp the sidebar collapses; below 720 sp the
    // header has no room for labeled tabs, so the bottom bar takes over and
    // the Phone overview becomes one column.
    let compact = adw::Breakpoint::new(adw::BreakpointCondition::new_length(
        adw::BreakpointConditionLengthType::MaxWidth,
        720.0,
        adw::LengthUnit::Sp,
    ));
    {
        let narrow = Rc::clone(&narrow);
        let narrow_tabs = narrow_tabs.clone();
        let title_stack = title_stack.clone();
        let phone = phone.clone();
        compact.connect_apply(move |_| {
            narrow.set(true);
            narrow_tabs.set_visible(true);
            title_stack.set_visible_child_name("title");
            phone.set_narrow(true);
        });
    }
    {
        let narrow = Rc::clone(&narrow);
        let narrow_tabs = narrow_tabs.clone();
        let title_stack = title_stack.clone();
        let current = Rc::clone(&current);
        let phone = phone.clone();
        compact.connect_unapply(move |_| {
            narrow.set(false);
            narrow_tabs.set_visible(false);
            title_stack.set_visible_child_name(if bottom_narrow_has_device(&current) {
                "switcher"
            } else {
                "title"
            });
            phone.set_narrow(false);
        });
    }
    window.add_breakpoint(compact);
    toolbar.add_bottom_bar(&narrow_tabs);

    let drop_overlay = gtk::Overlay::new();
    drop_overlay.set_child(Some(&toolbar));

    let drop_hint = gtk::Box::new(gtk::Orientation::Vertical, 8);
    drop_hint.add_css_class("osd");
    drop_hint.set_halign(gtk::Align::Center);
    drop_hint.set_valign(gtk::Align::Center);
    drop_hint.set_margin_start(24);
    drop_hint.set_margin_end(24);
    drop_hint.set_margin_top(18);
    drop_hint.set_margin_bottom(18);
    drop_hint.append(&gtk::Image::from_icon_name("document-send-symbolic"));
    let drop_label = gtk::Label::new(Some(&gettext(
        "Drop APKs to install, or files and folders to copy",
    )));
    drop_label.set_wrap(true);
    drop_label.set_justify(gtk::Justification::Center);
    drop_hint.append(&drop_label);
    drop_hint.set_visible(false);
    drop_overlay.add_overlay(&drop_hint);

    toast.set_child(Some(&drop_overlay));
    window.set_content(Some(&toast));

    let drop_target = gtk::DropTarget::new(gdk::FileList::static_type(), gdk::DragAction::COPY);
    let hint_for_enter = drop_hint.clone();
    drop_target.connect_enter(move |_, _, _| {
        hint_for_enter.set_visible(true);
        gdk::DragAction::COPY
    });
    let hint_for_leave = drop_hint.clone();
    drop_target.connect_leave(move |_| hint_for_leave.set_visible(false));

    let window_for_drop = window.downgrade();
    let current_for_drop = Rc::clone(&current);
    let toast_for_drop = toast.clone();
    let hint_for_drop = drop_hint.clone();
    let active_for_drop = Rc::clone(&active_transfers);
    let on_status_for_drop = Rc::clone(&on_transfer_status);
    let phone_for_drop = phone.clone();
    drop_target.connect_drop(move |_, value, _, _| {
        hint_for_drop.set_visible(false);
        let Ok(file_list) = value.get::<gdk::FileList>() else {
            return false;
        };
        let paths: Vec<std::path::PathBuf> = file_list
            .files()
            .iter()
            .filter_map(|file| file.path())
            .collect();

        if paths.is_empty() {
            toast_for_drop.add_toast(adw::Toast::new(&gettext(
                "Those files cannot be read from the sandbox",
            )));
            return false;
        }

        let device = current_for_drop
            .borrow()
            .clone()
            .filter(|device| device.state == DeviceState::Ready);
        let link = phone_for_drop.link();
        if device.is_none() && !link.as_ref().is_some_and(|link| link.connected()) {
            toast_for_drop.add_toast(adw::Toast::new(&gettext("Connect a phone first")));
            return false;
        }

        let Some(window) = window_for_drop.upgrade() else {
            return false;
        };
        if let Some(dialog) = transfers::present(
            &window,
            toolchain_for_drop.clone(),
            device,
            link,
            paths,
            Rc::clone(&on_status_for_drop),
        ) {
            *active_for_drop.borrow_mut() = Some(dialog);
        }
        true
    });
    drop_overlay.add_controller(drop_target);

    let (sender, receiver) = async_channel::unbounded::<DeviceEvent>();
    let had_devices = Rc::new(Cell::new(None::<bool>));

    match toolchain {
        Ok(toolchain) => {
            let monitor = adb::watch(toolchain, sender);

            let switcher_for_updates = switcher.clone();
            let devices_for_updates = Rc::clone(&devices);
            let stack_for_updates = stack.clone();
            let error_page_for_updates = error_page.clone();
            let split_for_updates = split.clone();
            let had_devices_for_updates = Rc::clone(&had_devices);

            glib::spawn_future_local(async move {
                // Dropping the monitor stops `adb track-devices`.
                let _monitor = monitor;

                while let Ok(event) = receiver.recv().await {
                    match event {
                        DeviceEvent::Listed(listed) => {
                            *devices_for_updates.borrow_mut() = listed.clone();
                            switcher_for_updates.update(&listed);

                            // CR-3: open on connect, close on disconnect. In a
                            // narrow window the sidebar stays an overlay the
                            // user opens; a manual toggle wins until the next
                            // connection change.
                            let any = !listed.is_empty();
                            if had_devices_for_updates.get() != Some(any) {
                                had_devices_for_updates.set(Some(any));
                                if any {
                                    if !split_for_updates.is_collapsed() {
                                        split_for_updates.set_show_sidebar(true);
                                    }
                                } else {
                                    split_for_updates.set_show_sidebar(false);
                                }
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

    // CR-3: when the window grows out of the narrow overlay, apply the
    // connection rule instead of whatever value libadwaita restored.
    let had_for_collapse = Rc::clone(&had_devices);
    split.connect_notify_local(Some("collapsed"), move |split, _| {
        if !split.is_collapsed() {
            split.set_show_sidebar(had_for_collapse.get().unwrap_or(false));
        }
    });

    // Below 550 sp the sidebar would squeeze the content: collapse it into an
    // overlay (AdwOverlaySplitView does not collapse on its own). Unapplying
    // the breakpoint restores the sidebar.
    let narrow = adw::Breakpoint::new(adw::BreakpointCondition::new_length(
        adw::BreakpointConditionLengthType::MaxWidth,
        550.0,
        adw::LengthUnit::Sp,
    ));
    let collapsed = glib::Value::from(true);
    narrow.add_setter(&split, "collapsed", Some(&collapsed));
    window.add_breakpoint(narrow);

    let settings_for_close = settings.clone();
    let split_for_close = split.clone();
    let session_for_close = session.clone();
    let terminal_for_close = terminal.clone();
    window.connect_close_request(move |window| {
        // C7: never leave scrcpy or a console command running after the window.
        session_for_close.stop();
        terminal_for_close.shutdown();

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

fn bottom_narrow_has_device(current: &Rc<RefCell<Option<Device>>>) -> bool {
    current.borrow().is_some()
}

fn show_selected(
    stack: &gtk::Stack,
    title_stack: &gtk::Stack,
    devices: &[Device],
    serial: Option<&str>,
    narrow: &Rc<Cell<bool>>,
) {
    let Some(device) = serial.and_then(|serial| devices.iter().find(|d| d.serial == serial)) else {
        title_stack.set_visible_child_name("title");
        stack.set_visible_child_name("empty");
        return;
    };

    if narrow.get() {
        title_stack.set_visible_child_name("title");
    } else {
        title_stack.set_visible_child_name("switcher");
    }

    match &device.state {
        DeviceState::Ready => {
            stack.set_visible_child_name("main");
        }
        DeviceState::Unauthorized => {
            title_stack.set_visible_child_name("title");
            stack.set_visible_child_name("unauthorized");
        }
        DeviceState::Offline => {
            title_stack.set_visible_child_name("title");
            stack.set_visible_child_name("offline");
        }
        DeviceState::Other(_) => {
            title_stack.set_visible_child_name("title");
            stack.set_visible_child_name("empty");
        }
    }
}

/// Open a GTK file chooser and feed the selected files into the transfer queue.
fn choose_files(parent: &impl IsA<gtk::Window>, apk_only: bool, send: Rc<dyn Fn(Vec<PathBuf>)>) {
    let dialog = gtk::FileDialog::new();
    let title = if apk_only {
        gettext("Install APKs")
    } else {
        gettext("Send files")
    };
    dialog.set_title(&title);

    if apk_only {
        let filter = gtk::FileFilter::new();
        filter.add_suffix("apk");
        filter.set_name(Some(&gettext("Android packages")));
        let filters = gio::ListStore::new::<gtk::FileFilter>();
        filters.append(&filter);
        dialog.set_filters(Some(&filters));
        dialog.set_default_filter(Some(&filter));
    }

    dialog.open_multiple(Some(parent), None::<&gio::Cancellable>, move |result| {
        let Ok(files) = result else {
            return;
        };
        let paths: Vec<PathBuf> = (0..files.n_items())
            .filter_map(|index| files.item(index))
            .filter_map(|item| item.downcast::<gio::File>().ok())
            .filter_map(|file| file.path())
            .collect();
        send(paths);
    });
}
