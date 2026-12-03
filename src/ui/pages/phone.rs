// SPDX-License-Identifier: GPL-3.0-or-later

//! Phone tab: the companion overview and its sub-pages (CR-18).
//!
//! Battery, connection and notification count come from the shared live state
//! that the sidebar poller keeps fresh. Notifications, messages, clipboard and
//! calls need the KDE Connect companion link (CR-19); until it exists each
//! entry opens its own page and states that plainly. No button pretends to
//! work: controls that need the link are disabled with the reason in their
//! tooltip, and a plugin that is off explains itself on its own page.

use std::cell::RefCell;
use std::rc::Rc;

use adw::prelude::*;
use gettextrs::gettext;

use crate::core::adb::{Device, DeviceState};
use crate::core::device_info::{BatteryStatus, DeviceInfo};
use crate::core::kdeconnect::identity::Peer;
use crate::core::kdeconnect::link::{Link, LinkEvent};
use crate::core::kdeconnect::trust::TrustedDevice;
use crate::core::live_info::LiveInfo;
use crate::core::plugins::{Plugin, Plugins};
use crate::ui::state::SharedState;

#[derive(Clone)]
pub struct PhonePage {
    root: gtk::Stack,
    views: gtk::Stack,
    current: Rc<RefCell<Option<Device>>>,
    live: Rc<RefCell<Option<LiveInfo>>>,
    info: Rc<RefCell<Option<DeviceInfo>>>,
    plugins: Rc<RefCell<Plugins>>,
    link_status: gtk::Label,
    live_widgets: LiveWidgets,
    /// Kept for the lifetime of the page: dropping it stops discovery and the
    /// TCP listener.
    _link: Option<Rc<Link>>,
    pages: Rc<Vec<SubPage>>,
}

/// The overview labels fed by `LiveInfo`; shared with the link event loop so
/// a battery packet updates them immediately instead of waiting for a poll.
#[derive(Clone)]
struct LiveWidgets {
    battery_value: gtk::Label,
    battery_state: gtk::Label,
    battery_bar: gtk::ProgressBar,
    wifi_value: gtk::Label,
    cell_value: gtk::Label,
    notif_value: gtk::Label,
    notif_page_count: gtk::Label,
}

impl LiveWidgets {
    fn apply(&self, live: Option<&LiveInfo>, info: Option<&DeviceInfo>, plugins: &Plugins) {
        let off = gettext("Off");

        let level = live
            .and_then(|live| live.battery_level)
            .or_else(|| info.and_then(|info| info.battery_level));
        let status = live
            .and_then(|live| live.battery_status)
            .or_else(|| info.and_then(|info| info.battery_status));
        if plugins.is_enabled(Plugin::Battery) {
            self.battery_value.set_label(
                &level
                    .map(|level| format!("{level}%"))
                    .unwrap_or_else(|| "—".to_owned()),
            );
            self.battery_state.set_label(&battery_state(status));
            self.battery_bar
                .set_fraction(level.map(|level| f64::from(level) / 100.0).unwrap_or(0.0));
        } else {
            self.battery_value.set_label(&off);
            self.battery_state.set_label("");
            self.battery_bar.set_fraction(0.0);
        }

        let wifi_on = live
            .and_then(|live| live.wifi_on)
            .or_else(|| info.and_then(|info| info.wifi_on));
        let rssi = live
            .and_then(|live| live.wifi_rssi)
            .or_else(|| info.and_then(|info| info.wifi_rssi));
        if plugins.is_enabled(Plugin::Connectivity) {
            self.wifi_value.set_label(&wifi_text(wifi_on, rssi));
        } else {
            self.wifi_value.set_label(&off);
        }

        let network = live
            .and_then(|live| live.network_type.clone())
            .or_else(|| info.and_then(|info| info.network_type.clone()));
        let signal = live
            .and_then(|live| live.signal_level)
            .or_else(|| info.and_then(|info| info.signal_level));
        if plugins.is_enabled(Plugin::Connectivity) {
            self.cell_value.set_label(&cell_text(network, signal));
        } else {
            self.cell_value.set_label(&off);
        }

        let count = live
            .and_then(|live| live.notification_count)
            .or_else(|| info.and_then(|info| info.notification_count));
        let count_text = count
            .map(|count| count.to_string())
            .unwrap_or_else(|| "—".to_owned());
        if plugins.is_enabled(Plugin::Notifications) {
            self.notif_value.set_label(&count_text);
            self.notif_page_count.set_label(&count_text);
        } else {
            self.notif_value.set_label(&off);
            self.notif_page_count.set_label(&off);
        }
    }
}

/// The parts of a sub-page that follow the plugin switches.
#[derive(Clone)]
struct SubPage {
    plugin: Plugin,
    name: String,
    banner: adw::Banner,
    body: gtk::Box,
}

impl PhonePage {
    pub fn new(current: Rc<RefCell<Option<Device>>>, state: SharedState) -> Self {
        let SharedState {
            info,
            live,
            plugins,
            link: shared_link,
            link_connected,
        } = state;

        let root = gtk::Stack::builder()
            .transition_type(gtk::StackTransitionType::Crossfade)
            .build();

        let placeholder = adw::StatusPage::builder()
            .icon_name("phone-symbolic")
            .title(gettext("No device selected"))
            .description(gettext("Pick a phone in the device popover."))
            .build();
        root.add_named(&placeholder, Some("placeholder"));

        let views = gtk::Stack::builder()
            .transition_type(gtk::StackTransitionType::SlideLeftRight)
            .vexpand(true)
            .build();

        let page = gtk::Box::new(gtk::Orientation::Vertical, 16);
        page.set_margin_top(24);
        page.set_margin_bottom(24);
        page.set_margin_start(28);
        page.set_margin_end(28);

        let header = gtk::Box::new(gtk::Orientation::Horizontal, 12);
        let title = gtk::Label::builder()
            .label(gettext("Phone"))
            .xalign(0.0)
            .build();
        title.add_css_class("title-1");
        header.append(&title);
        let link_status = gtk::Label::new(Some("—"));
        link_status.add_css_class("dim-label");
        link_status.set_hexpand(true);
        link_status.set_halign(gtk::Align::End);
        header.append(&link_status);
        page.append(&header);

        let banner = adw::Banner::new(&gettext(
            "Companion link not set up. The notifications list, messages, clipboard and calls need it.",
        ));
        banner.set_button_label(Some(&gettext("Link companion")));
        banner.connect_button_clicked({
            let views = views.clone();
            move |_| views.set_visible_child_name("link")
        });
        banner.set_revealed(true);
        page.append(&banner);

        let flow = gtk::FlowBox::builder()
            .selection_mode(gtk::SelectionMode::None)
            .max_children_per_line(2)
            .min_children_per_line(1)
            .homogeneous(true)
            .column_spacing(12)
            .row_spacing(12)
            .build();

        let (battery_card, battery_body) = card(&gettext("Battery"));
        let battery_value = gtk::Label::builder().label("—").xalign(0.0).build();
        battery_value.add_css_class("title-1");
        let battery_state = gtk::Label::builder().xalign(0.0).build();
        battery_state.add_css_class("dim-label");
        let battery_bar = gtk::ProgressBar::new();
        battery_bar.set_show_text(false);
        battery_bar.set_fraction(0.0);
        battery_bar.set_margin_top(4);
        battery_body.append(&battery_value);
        battery_body.append(&battery_state);
        battery_body.append(&battery_bar);
        flow.insert(&battery_card, -1);

        let (connection_card, connection_body) = card(&gettext("Connection"));
        let wifi_value = gtk::Label::new(Some("—"));
        let cell_value = gtk::Label::new(Some("—"));
        connection_body.append(&value_row(&gettext("Wi-Fi"), &wifi_value));
        connection_body.append(&value_row(&gettext("Cellular"), &cell_value));
        flow.insert(&connection_card, -1);

        let (notifications_card, notifications_body) = card(&gettext("Notifications"));
        let notif_value = gtk::Label::builder().label("—").xalign(0.0).build();
        notif_value.add_css_class("title-1");
        notifications_body.append(&notif_value);
        notifications_body.append(&status_label(&gettext(
            "Active notifications; the inbox needs the companion link.",
        )));
        notifications_body.append(&open_hint(&gettext("Open inbox")));
        let notifications_button = card_button(&notifications_card, &gettext("Open notifications"));
        notifications_button.connect_clicked({
            let views = views.clone();
            move |_| views.set_visible_child_name("notifications")
        });
        flow.insert(&notifications_button, -1);

        let (clipboard_card, clipboard_body) = card(&gettext("Clipboard"));
        clipboard_body.append(&status_label(&gettext(
            "Two-way text clipboard; needs the companion link.",
        )));
        clipboard_body.append(&open_hint(&gettext("Open manager")));
        let clipboard_button = card_button(&clipboard_card, &gettext("Open clipboard manager"));
        clipboard_button.connect_clicked({
            let views = views.clone();
            move |_| views.set_visible_child_name("clipboard")
        });
        flow.insert(&clipboard_button, -1);

        let (messages_card, messages_body) = card(&gettext("Messages"));
        messages_body.append(&status_label(&gettext(
            "Read and send SMS; needs the companion link.",
        )));
        messages_body.append(&open_hint(&gettext("Open messages")));
        let messages_button = card_button(&messages_card, &gettext("Open messages"));
        messages_button.connect_clicked({
            let views = views.clone();
            move |_| views.set_visible_child_name("messages")
        });
        flow.insert(&messages_button, -1);

        let (calls_card, calls_body) = card(&gettext("Calls"));
        calls_body.append(&status_label(&gettext(
            "Call state and ringer mute; needs the companion link.",
        )));
        calls_body.append(&open_hint(&gettext("Open telephony")));
        let calls_button = card_button(&calls_card, &gettext("Open telephony"));
        calls_button.connect_clicked({
            let views = views.clone();
            move |_| views.set_visible_child_name("telephony")
        });
        flow.insert(&calls_button, -1);

        page.append(&flow);

        let clamp = adw::Clamp::new();
        clamp.set_maximum_size(980);
        clamp.set_child(Some(&page));

        let scrolled = gtk::ScrolledWindow::builder()
            .hscrollbar_policy(gtk::PolicyType::Never)
            .vexpand(true)
            .child(&clamp)
            .build();
        views.add_named(&scrolled, Some("overview"));

        let (notif_page_banner, notif_page_body) =
            sub_page(&views, "notifications", &gettext("Notifications"));
        let notif_page_count = gtk::Label::builder().label("—").xalign(0.0).build();
        notif_page_count.add_css_class("title-1");
        notif_page_body.append(&notif_page_count);
        notif_page_body.append(&status_label(&gettext(
            "The inbox list needs the companion link. Until it is set up only the count is available.",
        )));
        let clear = gtk::Button::with_label(&gettext("Clear all"));
        clear.add_css_class("pill");
        clear.set_sensitive(false);
        clear.set_tooltip_text(Some(&gettext("Companion link required")));
        clear.set_halign(gtk::Align::Start);
        notif_page_body.append(&clear);

        let (clipboard_banner, clipboard_body) =
            sub_page(&views, "clipboard", &gettext("Clipboard Manager"));
        clipboard_body.append(&status_label(&gettext(
            "Copying text between the phone and this computer needs the companion link.",
        )));
        let sync = adw::SwitchRow::builder()
            .title(gettext("Sync text"))
            .subtitle(gettext("Companion link required"))
            .sensitive(false)
            .build();
        clipboard_body.append(&sync);

        let (messages_banner, messages_body) = sub_page(&views, "messages", &gettext("Messages"));
        messages_body.append(&status_label(&gettext(
            "Reading threads and sending SMS needs the companion link.",
        )));

        let (telephony_banner, telephony_body) =
            sub_page(&views, "telephony", &gettext("Telephony"));
        telephony_body.append(&status_label(&gettext(
            "Incoming calls and ringer mute need the companion link.",
        )));

        let (link_banner, link_body) = sub_page(&views, "link", &gettext("Link companion"));
        link_banner.set_revealed(false);
        link_body.append(&status_label(&gettext(
            "The companion link gives real-time battery, signal, notifications and messages without the GSConnect extension. adb still handles mirroring and file transfer.",
        )));

        let link_page_status = status_label(&gettext("Starting…"));
        link_body.append(&link_page_status);

        let (paired_card, paired_body) = card(&gettext("Paired devices"));
        let paired_empty = status_label(&gettext(
            "No paired phones. Pair one below to share notifications, messages and the clipboard.",
        ));
        let paired_list = gtk::ListBox::new();
        paired_list.set_selection_mode(gtk::SelectionMode::None);
        paired_list.add_css_class("boxed-list");
        paired_body.append(&paired_empty);
        paired_body.append(&paired_list);
        paired_card.set_visible(false);
        link_body.append(&paired_card);

        let (devices_card, devices_body) = card(&gettext("Devices on your network"));
        let link_empty = status_label(&gettext(
            "No phones found yet. Open KDE Connect on the phone and keep both devices on the same Wi-Fi.",
        ));
        let link_list = gtk::ListBox::new();
        link_list.set_selection_mode(gtk::SelectionMode::None);
        link_list.add_css_class("boxed-list");
        devices_body.append(&link_empty);
        devices_body.append(&link_list);

        let link_scan = gtk::Button::with_label(&gettext("Scan now"));
        link_scan.add_css_class("pill");
        link_scan.set_halign(gtk::Align::Start);
        link_scan.set_margin_top(6);
        devices_body.append(&link_scan);
        link_body.append(&devices_card);

        link_body.append(&status_label(&gettext(
            "Pairing uses the phone's KDE Connect app over an encrypted connection; it is separate from adb wireless debugging.",
        )));

        let live_widgets = LiveWidgets {
            battery_value: battery_value.clone(),
            battery_state: battery_state.clone(),
            battery_bar: battery_bar.clone(),
            wifi_value: wifi_value.clone(),
            cell_value: cell_value.clone(),
            notif_value: notif_value.clone(),
            notif_page_count: notif_page_count.clone(),
        };

        let (link_sender, link_receiver) = async_channel::unbounded::<LinkEvent>();
        let (link, start_error) = match Link::start(link_sender, plugins.borrow().clone()) {
            Ok(link) => {
                let link = Rc::new(link);
                *shared_link.borrow_mut() = Some(Rc::clone(&link));
                (Some(link), None)
            }
            Err(error) => (None, Some(error)),
        };

        let trusted: Rc<RefCell<Vec<TrustedDevice>>> = Rc::new(RefCell::new(
            link.as_ref().map(|link| link.trusted()).unwrap_or_default(),
        ));
        let connected: Rc<RefCell<Vec<String>>> = Rc::new(RefCell::new(Vec::new()));
        let peers: Rc<RefCell<Vec<Peer>>> = Rc::new(RefCell::new(Vec::new()));

        rebuild_link_page(
            &link_page_status,
            &link_list,
            &link_empty,
            &paired_card,
            &paired_list,
            &paired_empty,
            &trusted.borrow(),
            &connected.borrow(),
            &peers.borrow(),
            link.as_ref(),
            None,
        );
        link_banner.set_revealed(trusted.borrow().is_empty());

        if let Some(error) = start_error {
            link_page_status.set_label(&format!("{}: {error}", gettext("Link unavailable")));
            link_scan.set_sensitive(false);
            for widget in [&link_list, &paired_list] {
                widget.set_sensitive(false);
            }
        }

        link_scan.connect_clicked({
            let link = link.clone();
            let status = link_page_status.clone();
            move |_| {
                if let Some(link) = &link {
                    link.scan_now();
                    status.set_label(&gettext("Scanning…"));
                }
            }
        });

        {
            let peers = Rc::clone(&peers);
            let trusted = Rc::clone(&trusted);
            let connected = Rc::clone(&connected);
            let list = link_list.clone();
            let empty = link_empty.clone();
            let paired_card = paired_card.clone();
            let paired_list = paired_list.clone();
            let paired_empty = paired_empty.clone();
            let status = link_page_status.clone();
            let widgets = live_widgets.clone();
            let live = Rc::clone(&live);
            let info = Rc::clone(&info);
            let shared_plugins = Rc::clone(&plugins);
            let link_connected = Rc::clone(&link_connected);
            let notice: Rc<RefCell<Option<String>>> = Rc::new(RefCell::new(None));
            let open_requests: Rc<RefCell<Vec<String>>> = Rc::new(RefCell::new(Vec::new()));
            let banner = banner.clone();
            let link = link.clone();
            let host_name = link
                .as_ref()
                .map(|link| link.device_name().to_owned())
                .unwrap_or_default();
            let window_root = root.clone();

            glib::spawn_future_local(async move {
                while let Ok(event) = link_receiver.recv().await {
                    match event {
                        LinkEvent::Peer(peer) => {
                            // GSConnect announces this computer with the same
                            // host name; a phone is what the page lists.
                            if peer.identity.device_name == host_name {
                                continue;
                            }

                            let mut known = peers.borrow_mut();
                            match known
                                .iter_mut()
                                .find(|other| other.identity.device_id == peer.identity.device_id)
                            {
                                Some(other) => *other = peer,
                                None => known.push(peer),
                            }
                            drop(known);
                        }
                        LinkEvent::Pairing { device_name } => {
                            *notice.borrow_mut() =
                                Some(format!("{} {device_name}", gettext("Waiting for")));
                        }
                        LinkEvent::PairRequest {
                            device_id,
                            device_name,
                            fingerprint,
                            verification_key,
                        } => {
                            show_pair_request(
                                &window_root,
                                &link,
                                &notice,
                                &open_requests,
                                PairRequest {
                                    device_id,
                                    device_name,
                                    fingerprint,
                                    verification_key,
                                },
                            );
                        }
                        LinkEvent::Paired { device } => {
                            let mut known = trusted.borrow_mut();
                            match known.iter_mut().find(|other| other.id == device.id) {
                                Some(other) => *other = device,
                                None => known.push(device),
                            }
                            drop(known);
                            *notice.borrow_mut() = None;
                            paired_card.set_visible(true);
                            banner.set_revealed(false);
                        }
                        LinkEvent::Connected { device_id } => {
                            let mut ids = connected.borrow_mut();
                            if !ids.contains(&device_id) {
                                ids.push(device_id);
                            }
                            drop(ids);
                            link_connected.set(true);
                            *notice.borrow_mut() = None;
                        }
                        LinkEvent::Disconnected { device_id } => {
                            connected.borrow_mut().retain(|id| *id != device_id);
                            if connected.borrow().is_empty() {
                                link_connected.set(false);
                            }
                        }
                        LinkEvent::Unpaired { device_id } => {
                            trusted.borrow_mut().retain(|device| device.id != device_id);
                            connected.borrow_mut().retain(|id| *id != device_id);
                            link_connected.set(false);
                            *notice.borrow_mut() = None;
                            banner.set_revealed(trusted.borrow().is_empty());
                        }
                        LinkEvent::PairFailed { message } => {
                            *notice.borrow_mut() =
                                Some(format!("{}: {message}", gettext("Pairing failed")));
                        }
                        LinkEvent::Unavailable(error) => {
                            *notice.borrow_mut() =
                                Some(format!("{}: {error}", gettext("Link unavailable")));
                        }
                        LinkEvent::Battery { battery, .. } => {
                            {
                                let mut slot = live.borrow_mut();
                                let entry = slot.get_or_insert_with(LiveInfo::default);
                                if let Some(level) = battery.level {
                                    entry.battery_level = Some(level);
                                }
                                if let Some(charging) = battery.charging {
                                    entry.battery_status = Some(if charging {
                                        BatteryStatus::Charging
                                    } else {
                                        BatteryStatus::Discharging
                                    });
                                }
                            }
                            widgets.apply(
                                live.borrow().as_ref(),
                                info.borrow().as_ref(),
                                &shared_plugins.borrow(),
                            );
                        }
                        LinkEvent::Connectivity { connectivity, .. } => {
                            {
                                let mut slot = live.borrow_mut();
                                let entry = slot.get_or_insert_with(LiveInfo::default);
                                if connectivity.network_type.is_some() {
                                    entry.network_type = connectivity.network_type;
                                }
                                if connectivity.signal_level.is_some() {
                                    entry.signal_level = connectivity.signal_level;
                                }
                            }
                            widgets.apply(
                                live.borrow().as_ref(),
                                info.borrow().as_ref(),
                                &shared_plugins.borrow(),
                            );
                        }
                        LinkEvent::Ping { message, .. } => {
                            let text = message.unwrap_or_else(|| gettext("Ping from the phone"));
                            let notification =
                                gtk::gio::Notification::new(&gettext("Find my phone"));
                            notification.set_body(Some(&text));
                            if let Some(app) = gtk::gio::Application::default() {
                                app.send_notification(Some("kdeconnect-ping"), &notification);
                            }
                        }
                    }

                    rebuild_link_page(
                        &status,
                        &list,
                        &empty,
                        &paired_card,
                        &paired_list,
                        &paired_empty,
                        &trusted.borrow(),
                        &connected.borrow(),
                        &peers.borrow(),
                        link.as_ref(),
                        notice.borrow().as_deref(),
                    );
                }
            });
        }

        let pages = Rc::new(vec![
            SubPage {
                plugin: Plugin::Notifications,
                name: gettext("Notifications"),
                banner: notif_page_banner,
                body: notif_page_body,
            },
            SubPage {
                plugin: Plugin::Clipboard,
                name: gettext("Clipboard"),
                banner: clipboard_banner,
                body: clipboard_body,
            },
            SubPage {
                plugin: Plugin::Messages,
                name: gettext("Messages"),
                banner: messages_banner,
                body: messages_body,
            },
            SubPage {
                plugin: Plugin::Telephony,
                name: gettext("Telephony"),
                banner: telephony_banner,
                body: telephony_body,
            },
        ]);

        root.add_named(&views, Some("content"));
        root.set_visible_child_name("placeholder");

        Self {
            root,
            views,
            current,
            live,
            info,
            plugins,
            link_status,
            live_widgets,
            _link: link,
            pages,
        }
    }

    pub fn widget(&self) -> &gtk::Stack {
        &self.root
    }

    /// Open the companion link page from outside the tab, for example from a
    /// pairing notification. The page works without adb, so it is shown even
    /// when no phone is selected.
    pub fn show_link(&self) {
        self.root.set_visible_child_name("content");
        self.views.set_visible_child_name("link");
    }

    /// Re-read the shared live state; called on selection, on every poll and
    /// when the plugin switches change.
    pub fn refresh(&self) {
        let device = self.current.borrow().clone();
        let ready = device
            .as_ref()
            .is_some_and(|device| device.state == DeviceState::Ready);
        let on_link = self.views.visible_child_name().as_deref() == Some("link");
        self.root.set_visible_child_name(if ready || on_link {
            "content"
        } else {
            "placeholder"
        });
        if !ready {
            // The companion link page does not need adb; leave it open if the
            // user is pairing while no phone is selected.
            if !on_link {
                self.views.set_visible_child_name("overview");
            }
            return;
        }

        let Some(device) = device.filter(|device| device.state == DeviceState::Ready) else {
            return;
        };

        let transport = if device.is_usb() {
            gettext("USB")
        } else {
            gettext("Wi-Fi")
        };
        self.link_status.set_label(&format!("{transport} · adb"));

        let live = self.live.borrow().clone();
        let info = self.info.borrow().clone();

        let plugins = self.plugins.borrow();
        if let Some(link) = &self._link {
            // The phone should stop sending data for a plugin the user just
            // switched off, not merely hide it.
            link.set_plugins(plugins.clone());
        }
        self.live_widgets
            .apply(live.as_ref(), info.as_ref(), &plugins);

        for page in self.pages.iter() {
            let enabled = plugins.is_enabled(page.plugin);
            page.banner.set_revealed(!enabled);
            if !enabled {
                page.banner
                    .set_title(&format!("{}: {}", page.name, gettext("plugin is off.")));
            }
            page.body.set_sensitive(enabled);
        }
    }
}

/// Build a sub-page with a back button, a plugin banner and a body.
fn sub_page(views: &gtk::Stack, name: &str, title: &str) -> (adw::Banner, gtk::Box) {
    let page = gtk::Box::new(gtk::Orientation::Vertical, 12);
    page.set_margin_top(24);
    page.set_margin_bottom(24);
    page.set_margin_start(28);
    page.set_margin_end(28);

    let header = gtk::Box::new(gtk::Orientation::Horizontal, 6);
    let back = gtk::Button::builder()
        .icon_name("go-previous-symbolic")
        .tooltip_text(gettext("Back to the phone overview"))
        .build();
    back.add_css_class("flat");
    back.connect_clicked({
        let views = views.clone();
        move |_| views.set_visible_child_name("overview")
    });
    header.append(&back);
    let heading = gtk::Label::builder().label(title).xalign(0.0).build();
    heading.add_css_class("title-2");
    header.append(&heading);
    page.append(&header);

    let banner = adw::Banner::new("");
    banner.set_revealed(false);
    page.append(&banner);

    let body = gtk::Box::new(gtk::Orientation::Vertical, 10);
    page.append(&body);

    let clamp = adw::Clamp::new();
    clamp.set_maximum_size(760);
    clamp.set_child(Some(&page));

    let scrolled = gtk::ScrolledWindow::builder()
        .hscrollbar_policy(gtk::PolicyType::Never)
        .vexpand(true)
        .child(&clamp)
        .build();
    views.add_named(&scrolled, Some(name));

    (banner, body)
}

/// A pairing request from the phone, shown before anything is pinned.
struct PairRequest {
    device_id: String,
    device_name: String,
    fingerprint: String,
    verification_key: String,
}

/// Show KDE Connect's confirmation: the short key must match the phone's.
fn show_pair_request(
    root: &gtk::Stack,
    link: &Option<Rc<Link>>,
    notice: &Rc<RefCell<Option<String>>>,
    open_requests: &Rc<RefCell<Vec<String>>>,
    request: PairRequest,
) {
    if open_requests.borrow().contains(&request.device_id) {
        return;
    }
    open_requests.borrow_mut().push(request.device_id.clone());

    let key = if request.verification_key.is_empty() {
        gettext("The phone did not send a verification key.")
    } else {
        request.verification_key.clone()
    };
    let body = format!(
        "{}\n\n{}\n\n{}\n{}",
        gettext("Make sure this key matches the one shown on the phone:"),
        key,
        gettext("Certificate fingerprint:"),
        request.fingerprint
    );

    let dialog = adw::AlertDialog::builder()
        .heading(format!("{} {}", gettext("Pair with"), request.device_name))
        .body(body)
        .build();
    dialog.add_response("reject", &gettext("Reject"));
    dialog.add_response("accept", &gettext("Accept"));
    dialog.set_response_appearance("accept", adw::ResponseAppearance::Suggested);
    dialog.set_default_response(Some("reject"));
    dialog.set_close_response("reject");

    *notice.borrow_mut() = Some(format!(
        "{} {}",
        gettext("Pairing request from"),
        request.device_name
    ));

    dialog.connect_response(None, {
        let link = link.clone();
        let device_id = request.device_id.clone();
        let device_name = request.device_name.clone();
        let open_requests = Rc::clone(open_requests);
        let notice = Rc::clone(notice);
        move |_, response| {
            open_requests.borrow_mut().retain(|id| *id != device_id);
            if let Some(link) = &link {
                if response == "accept" {
                    link.accept(&device_id);
                    *notice.borrow_mut() =
                        Some(format!("{} {device_name}", gettext("Pairing with")));
                } else {
                    link.reject(&device_id);
                    *notice.borrow_mut() =
                        Some(format!("{}{device_name}", gettext("Pairing rejected for ")));
                }
            }
        }
    });

    let parent = root
        .root()
        .and_then(|root| root.downcast::<gtk::Window>().ok());
    dialog.present(parent.as_ref());
}

/// Refresh the page status and both lists from the current link state.
#[allow(clippy::too_many_arguments)]
fn rebuild_link_page(
    status: &gtk::Label,
    list: &gtk::ListBox,
    empty: &gtk::Label,
    paired_card: &gtk::Box,
    paired_list: &gtk::ListBox,
    paired_empty: &gtk::Label,
    trusted: &[TrustedDevice],
    connected: &[String],
    peers: &[Peer],
    link: Option<&Rc<Link>>,
    notice: Option<&str>,
) {
    let text = if let Some(notice) = notice {
        notice.to_owned()
    } else if link.is_none() {
        gettext("Link unavailable.")
    } else if let Some(device) = trusted.iter().find(|device| connected.contains(&device.id)) {
        format!("{}{}", gettext("Connected to "), device.name)
    } else if let Some(device) = trusted.first() {
        format!(
            "{}{} {}",
            gettext("Paired with "),
            device.name,
            gettext("- waiting for the phone")
        )
    } else {
        gettext("Not paired. Pair a phone from the list below.")
    };
    status.set_label(&text);

    rebuild_link_lists(
        list,
        empty,
        paired_card,
        paired_list,
        paired_empty,
        trusted,
        connected,
        peers,
        link,
    );
}

/// Replace the paired and discovered rows. Paired phones move to the first
/// card and are no longer offered for pairing again.
#[allow(clippy::too_many_arguments)]
fn rebuild_link_lists(
    list: &gtk::ListBox,
    empty: &gtk::Label,
    paired_card: &gtk::Box,
    paired_list: &gtk::ListBox,
    paired_empty: &gtk::Label,
    trusted: &[TrustedDevice],
    connected: &[String],
    peers: &[Peer],
    link: Option<&Rc<Link>>,
) {
    while let Some(row) = list.row_at_index(0) {
        list.remove(&row);
    }
    while let Some(row) = paired_list.row_at_index(0) {
        paired_list.remove(&row);
    }

    paired_card.set_visible(!trusted.is_empty());
    paired_empty.set_visible(trusted.is_empty());

    for device in trusted {
        let online = connected.contains(&device.id);
        let row = adw::ActionRow::builder()
            .title(device.name.as_str())
            .subtitle(format!(
                "{} · {} {}",
                if online {
                    gettext("Connected")
                } else {
                    gettext("Offline")
                },
                gettext("protocol"),
                device.protocol_version
            ))
            .build();
        row.add_prefix(&gtk::Image::from_icon_name(if online {
            "network-wireless-signal-excellent-symbolic"
        } else {
            "network-offline-symbolic"
        }));

        let unpair = gtk::Button::with_label(&gettext("Unpair"));
        unpair.add_css_class("flat");
        unpair.set_valign(gtk::Align::Center);
        unpair.set_tooltip_text(Some(&gettext(
            "Forget this phone and remove its certificate",
        )));
        unpair.connect_clicked({
            let link = link.cloned();
            let device_id = device.id.clone();
            move |_| {
                if let Some(link) = &link {
                    link.unpair(&device_id);
                }
            }
        });
        row.add_suffix(&unpair);
        paired_list.append(&row);
    }

    let unpaired: Vec<&Peer> = peers
        .iter()
        .filter(|peer| {
            !trusted
                .iter()
                .any(|device| device.id == peer.identity.device_id)
        })
        .collect();

    empty.set_visible(unpaired.is_empty());
    for peer in unpaired {
        let address = std::net::SocketAddr::new(peer.address, peer.tcp_port);
        let row = adw::ActionRow::builder()
            .title(peer.identity.device_name.as_str())
            .subtitle(format!("{address} · {}", gettext("Not paired")))
            .build();
        row.add_prefix(&gtk::Image::from_icon_name("phone-symbolic"));

        let pair = gtk::Button::with_label(&gettext("Pair"));
        pair.add_css_class("suggested-action");
        pair.add_css_class("pill");
        pair.set_valign(gtk::Align::Center);
        pair.connect_clicked({
            let link = link.cloned();
            let peer = (*peer).clone();
            move |button| {
                if let Some(link) = &link {
                    button.set_sensitive(false);
                    button.set_label(&gettext("Pairing…"));
                    link.pair(peer.clone());
                }
            }
        });
        row.add_suffix(&pair);
        list.append(&row);
    }
}

fn card(title: &str) -> (gtk::Box, gtk::Box) {
    let heading = gtk::Label::builder().label(title).xalign(0.0).build();
    heading.add_css_class("dim-label");
    heading.add_css_class("caption");

    let body = gtk::Box::new(gtk::Orientation::Vertical, 6);
    let inner = gtk::Box::new(gtk::Orientation::Vertical, 6);
    inner.set_margin_top(12);
    inner.set_margin_bottom(12);
    inner.set_margin_start(14);
    inner.set_margin_end(14);
    inner.append(&heading);
    inner.append(&body);

    let card = gtk::Box::new(gtk::Orientation::Vertical, 0);
    card.add_css_class("card");
    card.set_hexpand(true);
    card.set_size_request(240, -1);
    card.append(&inner);

    (card, body)
}

/// A card that opens its own page; disabled controls on that page explain the
/// missing feature instead of pretending to work.
fn card_button(card: &gtk::Box, label: &str) -> gtk::Button {
    let button = gtk::Button::builder()
        .child(card)
        .has_frame(false)
        .hexpand(true)
        .build();
    button.add_css_class("flat");
    button.set_tooltip_text(Some(label));
    button
}

fn value_row(name: &str, value: &gtk::Label) -> gtk::Box {
    let label = gtk::Label::builder().label(name).xalign(0.0).build();
    label.add_css_class("dim-label");
    value.set_hexpand(true);
    value.set_halign(gtk::Align::End);

    let row = gtk::Box::new(gtk::Orientation::Horizontal, 8);
    row.append(&label);
    row.append(value);
    row
}

fn status_label(text: &str) -> gtk::Label {
    let label = gtk::Label::builder()
        .label(text)
        .xalign(0.0)
        .wrap(true)
        .build();
    label.add_css_class("dim-label");
    label
}

fn open_hint(text: &str) -> gtk::Label {
    let label = gtk::Label::builder().label(text).xalign(0.0).build();
    label.add_css_class("accent");
    label
}

fn battery_state(status: Option<BatteryStatus>) -> String {
    match status {
        Some(BatteryStatus::Charging) => gettext("Charging"),
        Some(BatteryStatus::Discharging) => gettext("Discharging"),
        Some(BatteryStatus::NotCharging) => gettext("Not charging"),
        Some(BatteryStatus::Full) => gettext("Full"),
        _ => "—".to_owned(),
    }
}

fn wifi_text(on: Option<bool>, rssi: Option<i32>) -> String {
    match on {
        Some(false) => gettext("Off"),
        Some(true) => match rssi {
            Some(rssi) => format!("{rssi} dBm"),
            None => gettext("On"),
        },
        None => "—".to_owned(),
    }
}

fn cell_text(network: Option<String>, level: Option<u8>) -> String {
    match (network, level) {
        (Some(network), Some(level)) => format!("{network} · {level}/4"),
        (Some(network), None) => network,
        (None, Some(level)) => format!("{level}/4"),
        (None, None) => "—".to_owned(),
    }
}
