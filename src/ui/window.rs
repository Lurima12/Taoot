// SPDX-License-Identifier: GPL-3.0-or-later

use std::cell::{Cell, RefCell};
use std::path::PathBuf;
use std::rc::Rc;

use adw::prelude::*;
use gettextrs::gettext;
use gtk::gdk;
use gtk::gio;
use gtk::glib;
use gtk::glib::variant::ToVariant;

use crate::config;
use crate::core::adb::{self, Device, DeviceEvent, DeviceState};
use crate::core::autostart;
use crate::core::commands::Commands;
use crate::core::plugins::Plugin;
use crate::core::session::Session;
use crate::core::toolchain::Toolchain;
use crate::ui::device_switcher::DeviceSwitcher;
use crate::ui::dialogs::{
    add_device, commands as commands_dialog, device_details, plugins, remote_input, shortcuts,
    transfers,
};
use crate::ui::layout::{self, WindowMode};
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
        // A hard floor: below this the header, the bottom tab bar and the
        // single-column cards start to clip instead of re-flowing.
        .width_request(400)
        .height_request(540)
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

    let empty_actions = gtk::Box::new(gtk::Orientation::Vertical, 6);
    empty_actions.set_halign(gtk::Align::Center);
    let add_button = gtk::Button::with_label(&gettext("Add device"));
    add_button.add_css_class("suggested-action");
    add_button.set_halign(gtk::Align::Center);
    let on_add_for_button = Rc::clone(&on_add);
    add_button.connect_clicked(move |_| on_add_for_button());
    let link_button = gtk::Button::with_label(&gettext("Use the companion link"));
    link_button.add_css_class("pill");
    link_button.set_halign(gtk::Align::Center);
    link_button.connect_clicked({
        let app = app.clone();
        move |_| {
            app.activate_action("win.open-link", None);
        }
    });
    empty_actions.append(&add_button);
    empty_actions.append(&link_button);
    empty_page.set_child(Some(&empty_actions));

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

    // CR-44: Ring lives outside the sidebar, left of the content header's
    // sidebar toggle. It rings the linked phone while Find phone is on.
    let ring = gtk::Button::builder()
        .icon_name("taoot-ring-symbolic")
        .tooltip_text(gettext("Ring"))
        .build();
    ring.add_css_class("flat");
    ring.update_property(&[gtk::accessible::Property::Label(&gettext("Ring"))]);
    ring.connect_clicked({
        let link = Rc::clone(&state.link);
        let plugins = Rc::clone(&state.plugins);
        move |_| {
            if !plugins.borrow().is_enabled(Plugin::FindPhone) {
                return;
            }
            if let Some(link) = link.borrow().as_ref() {
                link.ping();
            }
        }
    });
    let refresh_ring: Rc<dyn Fn()> = {
        let ring = ring.clone();
        let link_connected = Rc::clone(&state.link_connected);
        let plugins = Rc::clone(&state.plugins);
        Rc::new(move || {
            let connected = link_connected.get();
            let enabled = connected && plugins.borrow().is_enabled(Plugin::FindPhone);
            ring.set_sensitive(enabled);
            let tooltip = if enabled {
                gettext("Ring")
            } else if connected {
                gettext("Ring · find phone plugin is off")
            } else {
                gettext("Ring · companion link required")
            };
            ring.set_tooltip_text(Some(&tooltip));
        })
    };
    refresh_ring();

    let logs = LogsPage::new();
    // CR-44: with the Mirroring card removed, page feedback goes to toasts.
    let on_mirror_status: Rc<dyn Fn(String)> = {
        let toast = toast.clone();
        Rc::new(move |text| {
            if !text.is_empty() {
                toast.add_toast(adw::Toast::new(&text));
            }
        })
    };
    let mirror = MirrorPage::new(
        Rc::clone(&current),
        Rc::clone(&info),
        toolchain_for_ui.clone(),
        session.clone(),
        logs.clone(),
        on_mirror_status,
    );
    let terminal = TerminalPage::new(toolchain_for_ui.clone(), Rc::clone(&current));
    let phone = PhonePage::new(Rc::clone(&current), state.clone(), Rc::clone(&refresh_ring));

    let view_stack = adw::ViewStack::new();
    // Phone is first and is the page the window opens on.
    view_stack.add_titled_with_icon(
        phone.widget(),
        Some("phone"),
        &gettext("Phone"),
        "phone-symbolic",
    );
    view_stack.add_titled_with_icon(
        mirror.widget(),
        Some("mirror"),
        &gettext("Mirror"),
        "video-display-symbolic",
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
    // Medium and narrow windows move the tabs to a bottom bar with the icon
    // above the label (CR-42); the breakpoint reveals it.
    let view_switcher_bar = adw::ViewSwitcherBar::builder()
        .stack(&view_stack)
        .reveal(false)
        .build();

    let switcher = DeviceSwitcher::new();
    switcher.connect_add_device({
        let on_add = Rc::clone(&on_add);
        move || on_add()
    });

    let mirror_for_info = mirror.clone();
    let on_info: Rc<dyn Fn()> = Rc::new(move || mirror_for_info.refresh());

    switcher.connect_details({
        let window = window.downgrade();
        let toolchain = toolchain_for_ui.clone();
        let info = Rc::clone(&info);
        let on_info = Rc::clone(&on_info);
        move |device| {
            let Some(window) = window.upgrade() else {
                return;
            };
            device_details::present(
                &window,
                device,
                toolchain.clone(),
                Rc::clone(&info),
                Rc::clone(&on_info),
            );
        }
    });
    switcher.update(&devices.borrow());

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
        let current = Rc::clone(&current);
        let phone = phone.clone();
        let toolchain = toolchain_for_ui.clone();
        Rc::new(move || {
            let Some(window) = window.upgrade() else {
                return;
            };
            let adb_ready = current
                .borrow()
                .as_ref()
                .is_some_and(|device| device.state == DeviceState::Ready);
            let linked = phone.link().is_some_and(|link| link.connected());
            if adb_ready || !linked {
                choose_files(&window, true, Rc::clone(&send));
                return;
            }

            // Only the companion link is up: the KDE Connect share plugin can
            // deliver the APK but cannot install it. Say so and offer the adb
            // route instead of silently dropping it in Downloads.
            let dialog = adw::AlertDialog::builder()
                .heading(gettext("Install APKs needs adb"))
                .body(gettext(
                    "With only the companion link the APK is saved to the phone's \
                     Downloads and you install it there. Wireless debugging lets \
                     Taoot install it over Wi-Fi instead.",
                ))
                .build();
            dialog.add_response("cancel", &gettext("Cancel"));
            dialog.add_response("send", &gettext("Send the APK instead"));
            if toolchain.is_some() {
                dialog.add_response("wireless", &gettext("Set up wireless debugging"));
                dialog.set_response_appearance("wireless", adw::ResponseAppearance::Suggested);
                dialog.set_default_response(Some("wireless"));
            } else {
                dialog.set_default_response(Some("send"));
            }
            dialog.set_close_response("cancel");

            let window_for_response = window.clone();
            let send_for_response = Rc::clone(&send);
            let current_for_response = Rc::clone(&current);
            let toolchain_for_response = toolchain.clone();
            dialog.connect_response(None, move |_, response| match response {
                "wireless" => add_device::present(
                    &window_for_response,
                    toolchain_for_response.clone(),
                    current_for_response.borrow().clone(),
                ),
                "send" => choose_files(&window_for_response, true, Rc::clone(&send_for_response)),
                _ => {}
            });
            dialog.present(Some(&window));
        })
    };

    let phone_for_live = phone.clone();
    let on_live: Rc<dyn Fn()> = Rc::new(move || phone_for_live.refresh());

    let on_commands: Rc<dyn Fn()> = {
        let window = window.downgrade();
        let commands = Rc::clone(&commands);
        let plugins = Rc::clone(&plugins);
        let toolchain = toolchain_for_ui.clone();
        let current = Rc::clone(&current);
        let phone = phone.clone();
        Rc::new(move || {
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
        })
    };

    let on_remote_input: Rc<dyn Fn()> = {
        let window = window.downgrade();
        let phone = phone.clone();
        Rc::new(move || {
            let Some(window) = window.upgrade() else {
                return;
            };
            remote_input::present(&window, phone.clone());
        })
    };

    let sidebar = Sidebar::new(
        switcher.widget(),
        toolchain_for_ui.clone(),
        state.clone(),
        SidebarCallbacks {
            on_info: Rc::clone(&on_info),
            on_live: Rc::clone(&on_live),
            on_show_transfers: Rc::clone(&on_show_transfers),
            on_send_files,
            on_install_apks,
            on_commands: Rc::clone(&on_commands),
            on_remote_input: Rc::clone(&on_remote_input),
        },
    );

    *sidebar_slot.borrow_mut() = Some(sidebar.clone());

    let stack_for_selection = stack.clone();
    let devices_for_selection = Rc::clone(&devices);
    let current_for_selection = Rc::clone(&current);
    let sidebar_for_selection = sidebar.clone();
    let mirror_for_selection = mirror.clone();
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
        let linked = phone_for_selection
            .link()
            .is_some_and(|link| link.connected() || !link.trusted().is_empty());
        show_selected(
            &stack_for_selection,
            &devices_for_selection.borrow(),
            serial.as_deref(),
            linked,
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

    let content_header = adw::HeaderBar::new();

    // CR-44: Ring sits just left of the sidebar toggle, outside the sidebar.
    content_header.pack_start(&ring);

    let sidebar_button = gtk::ToggleButton::builder()
        .icon_name("sidebar-show-symbolic")
        .tooltip_text(gettext("Show Sidebar"))
        .build();
    content_header.pack_start(&sidebar_button);

    // CR-44: one suggested Mirroring/Stop button lives beside the sidebar
    // toggle; it starts a session and doubles as Stop while one runs.
    let mirroring = mirror.mirroring_widget().clone();
    content_header.pack_start(&mirroring);

    content_header.set_title_widget(Some(&view_switcher));

    let menu = gio::Menu::new();
    menu.append(Some(&gettext("Shortcuts")), Some("app.shortcuts"));
    menu.append(Some(&gettext("Toolchain")), Some("app.toolchain"));
    menu.append(Some(&gettext("Commands")), Some("app.commands"));
    menu.append(Some(&gettext("Remote input")), Some("app.remote-input"));
    menu.append(Some(&gettext("Plugins & Advanced")), Some("app.plugins"));
    menu.append(Some(&gettext("Start at Login")), Some("app.start-at-login"));
    menu.append(Some(&gettext("About Taoot")), Some("app.about"));
    menu.append(Some(&gettext("Quit Taoot")), Some("app.quit-taoot"));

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
        let on_commands = Rc::clone(&on_commands);
        commands_action.connect_activate(move |_, _| on_commands());
    }
    if app.lookup_action("commands").is_none() {
        app.add_action(&commands_action);
    }

    let remote_action = gio::SimpleAction::new("remote-input", None);
    {
        let on_remote_input = Rc::clone(&on_remote_input);
        remote_action.connect_activate(move |_, _| on_remote_input());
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
        let refresh_ring = Rc::clone(&refresh_ring);
        plugins_action.connect_activate(move |_, _| {
            let Some(window) = window.upgrade() else {
                return;
            };
            let sidebar = sidebar.clone();
            let phone = phone.clone();
            let refresh_ring = Rc::clone(&refresh_ring);
            let on_changed: Rc<dyn Fn()> = Rc::new(move || {
                sidebar.refresh_plugins();
                phone.refresh();
                refresh_ring();
            });
            plugins::present(&window, Rc::clone(&plugins), on_changed);
        });
    }
    if app.lookup_action("plugins").is_none() {
        app.add_action(&plugins_action);
    }

    // CR-43: the portal owns the real autostart file. Keep the checkbox on the
    // last confirmed state; only GSettings and the action update after the
    // portal answers successfully.
    let start_at_login_action = gio::SimpleAction::new_stateful(
        "start-at-login",
        None,
        &settings.boolean("start-at-login").to_variant(),
    );
    {
        let action = start_at_login_action.clone();
        let settings = settings.clone();
        let toast = toast.clone();
        let busy = Rc::new(Cell::new(false));
        action.connect_change_state(move |action, value| {
            let Some(requested) = value.and_then(|value| value.get::<bool>()) else {
                return;
            };
            if busy.replace(true) {
                return;
            }
            action.set_enabled(false);
            let action = action.clone();
            let settings = settings.clone();
            let toast = toast.clone();
            let busy = Rc::clone(&busy);
            glib::spawn_future_local(async move {
                let result = gio::spawn_blocking(move || autostart::set_enabled(requested)).await;
                busy.set(false);
                action.set_enabled(true);
                match result {
                    Ok(Ok(actual)) => {
                        let _ = settings.set_boolean("start-at-login", actual);
                        action.set_state(&actual.to_variant());
                        if actual {
                            toast.add_toast(adw::Toast::new(&gettext(
                                "Taoot will start at login and keep the companion link ready without opening a window.",
                            )));
                        } else {
                            toast.add_toast(adw::Toast::new(&gettext(
                                "Taoot will no longer start at login.",
                            )));
                        }
                    }
                    Ok(Err(error)) => {
                        toast.add_toast(adw::Toast::new(&format!(
                            "{}: {error}",
                            gettext("Could not change Start at Login")
                        )));
                    }
                    Err(_) => {
                        toast.add_toast(adw::Toast::new(&gettext(
                            "Could not change Start at Login",
                        )));
                    }
                }
            });
        });
    }
    if app.lookup_action("start-at-login").is_none() {
        app.add_action(&start_at_login_action);
    }

    let menu_button = gtk::MenuButton::builder()
        .icon_name("open-menu-symbolic")
        .menu_model(&menu)
        .tooltip_text(gettext("Main Menu"))
        .build();
    content_header.pack_end(&menu_button);

    let content_view = adw::ToolbarView::new();
    content_view.add_top_bar(&content_header);
    content_view.add_bottom_bar(&view_switcher_bar);
    content_view.set_content(Some(&stack));

    let split = adw::OverlaySplitView::builder()
        .sidebar(sidebar.widget())
        .content(&content_view)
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

    // Wide/medium breakpoint. Below 900 sp the header tabs move to the bottom
    // bar (icon above label), the Phone overview becomes one column and the
    // sidebar stays docked; the narrow breakpoint below overrides all of it.
    let compact = adw::Breakpoint::new(adw::BreakpointCondition::new_length(
        adw::BreakpointConditionLengthType::MaxWidth,
        layout::MEDIUM_MAX_WIDTH,
        adw::LengthUnit::Sp,
    ));
    {
        let content_header = content_header.clone();
        let view_switcher = view_switcher.clone();
        let view_switcher_bar = view_switcher_bar.clone();
        let phone = phone.clone();
        let split = split.clone();
        compact.connect_apply(move |_| {
            apply_window_mode(
                WindowMode::Medium,
                &content_header,
                &view_switcher,
                &view_switcher_bar,
                &phone,
                &split,
            );
        });
    }
    {
        let content_header = content_header.clone();
        let view_switcher = view_switcher.clone();
        let view_switcher_bar = view_switcher_bar.clone();
        let phone = phone.clone();
        let split = split.clone();
        compact.connect_unapply(move |_| {
            apply_window_mode(
                WindowMode::Wide,
                &content_header,
                &view_switcher,
                &view_switcher_bar,
                &phone,
                &split,
            );
        });
    }
    window.add_breakpoint(compact);

    let drop_overlay = gtk::Overlay::new();
    drop_overlay.set_child(Some(&split));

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

    // Narrow breakpoint (<= 720 sp), added last so it takes priority when both
    // conditions match: libadwaita applies only one breakpoint at a time, so
    // this breakpoint must set the complete narrow state (bottom tabs, one
    // overview column and the sidebar as an overlay; AdwOverlaySplitView does
    // not collapse on its own). Unapplying restores the wide state; growing
    // from narrow to medium then applies the medium breakpoint.
    let narrow = adw::Breakpoint::new(adw::BreakpointCondition::new_length(
        adw::BreakpointConditionLengthType::MaxWidth,
        layout::NARROW_MAX_WIDTH,
        adw::LengthUnit::Sp,
    ));
    {
        let content_header = content_header.clone();
        let view_switcher = view_switcher.clone();
        let view_switcher_bar = view_switcher_bar.clone();
        let phone = phone.clone();
        let split = split.clone();
        narrow.connect_apply(move |_| {
            apply_window_mode(
                WindowMode::Narrow,
                &content_header,
                &view_switcher,
                &view_switcher_bar,
                &phone,
                &split,
            );
        });
    }
    {
        let content_header = content_header.clone();
        let view_switcher = view_switcher.clone();
        let view_switcher_bar = view_switcher_bar.clone();
        let phone = phone.clone();
        let split = split.clone();
        narrow.connect_unapply(move |_| {
            apply_window_mode(
                WindowMode::Wide,
                &content_header,
                &view_switcher,
                &view_switcher_bar,
                &phone,
                &split,
            );
        });
    }
    window.add_breakpoint(narrow);

    let settings_for_close = settings.clone();
    let split_for_close = split.clone();
    let session_for_close = session.clone();
    let terminal_for_close = terminal.clone();
    let phone_for_close = phone.clone();
    let app_for_close = app.clone();
    window.connect_close_request(move |window| {
        // C7: never leave scrcpy or a console command running after the window.
        session_for_close.stop();
        phone_for_close.stop_remote_input();
        terminal_for_close.shutdown();

        // Skip the value the breakpoint forced while the window was narrow.
        if !split_for_close.is_collapsed() {
            let _ =
                settings_for_close.set_boolean("sidebar-visible", split_for_close.shows_sidebar());
        }
        let _ = settings_for_close.set_int("window-width", window.width());
        let _ = settings_for_close.set_int("window-height", window.height());

        // Keep the companion link alive: hide the window instead of closing
        // it, and offer Open/Quit from a notification. The mirroring session,
        // console and portal input are still stopped above.
        window.set_visible(false);
        let notification = gtk::gio::Notification::new(&gettext("Taoot is running in the background"));
        notification.set_body(Some(&gettext(
            "The companion link stays connected. Open Taoot from here or the app icon; use Quit Taoot to stop it.",
        )));
        notification.add_button(&gettext("Open"), "app.open");
        notification.add_button(&gettext("Quit"), "app.quit-taoot");
        app_for_close.send_notification(Some("background"), &notification);
        glib::Propagation::Stop
    });

    window
}

/// Apply the tabs, overview and sidebar layout for `mode` (CR-42).
/// Libadwaita applies only one breakpoint at a time, so every mode sets all
/// three pieces of state rather than relying on another breakpoint's setters.
fn apply_window_mode(
    mode: WindowMode,
    header: &adw::HeaderBar,
    view_switcher: &adw::ViewSwitcher,
    view_switcher_bar: &adw::ViewSwitcherBar,
    phone: &PhonePage,
    split: &adw::OverlaySplitView,
) {
    if mode.tabs_in_bottom_bar() {
        header.set_title_widget(None::<&gtk::Widget>);
        view_switcher_bar.set_reveal(true);
    } else {
        view_switcher_bar.set_reveal(false);
        header.set_title_widget(Some(view_switcher));
    }
    phone.set_narrow(mode.single_column_overview());
    split.set_collapsed(mode.sidebar_overlay());
}

fn show_selected(stack: &gtk::Stack, devices: &[Device], serial: Option<&str>, linked: bool) {
    let Some(device) = serial.and_then(|serial| devices.iter().find(|d| d.serial == serial)) else {
        // A paired companion link is enough to use the Phone tab; adb is not
        // required for battery, notifications, messages, clipboard or calls.
        stack.set_visible_child_name(if linked { "main" } else { "empty" });
        return;
    };

    match &device.state {
        DeviceState::Ready => {
            stack.set_visible_child_name("main");
        }
        DeviceState::Unauthorized => {
            stack.set_visible_child_name("unauthorized");
        }
        DeviceState::Offline => {
            stack.set_visible_child_name("offline");
        }
        DeviceState::Other(_) => {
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
