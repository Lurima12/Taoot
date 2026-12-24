// SPDX-License-Identifier: GPL-3.0-or-later

//! Phone tab: the companion overview and its sub-pages (CR-18).
//!
//! Battery, connection and notification count come from the shared live state
//! that the sidebar poller keeps fresh. Notifications, messages, clipboard and
//! calls need the KDE Connect companion link (CR-19); until it exists each
//! entry opens its own page and states that plainly. No button pretends to
//! work: controls that need the link are disabled with the reason in their
//! tooltip, and a plugin that is off explains itself on its own page.

use std::cell::{Cell, RefCell};
use std::collections::HashMap;
use std::rc::Rc;

use adw::prelude::*;
use gettextrs::gettext;

use crate::core::adb::{Device, DeviceState};
use crate::core::clipboard::{ClipboardHistory, ClipboardSource};
use crate::core::device_info::{BatteryStatus, DeviceInfo};
use crate::core::kdeconnect::identity::{DeviceType, Peer};
use crate::core::kdeconnect::link::{Link, LinkEvent};
use crate::core::kdeconnect::plugins::{
    Notification, NotificationUpdate, SmsAttachment, SmsMessage,
};
use crate::core::kdeconnect::trust::TrustedDevice;
use crate::core::live_info::LiveInfo;
use crate::core::plugins::{Plugin, Plugins};
use crate::core::remote_input::{RemoteInput, SessionStatus};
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
    /// The same manager, reachable from the window so the transfers dialog
    /// can send files over Wi-Fi without duplicating the link.
    link_handle: Rc<RefCell<Option<Rc<Link>>>>,
    /// The overview grid and its cards, re-flowed to one column in a narrow
    /// window where two columns would squeeze the cards.
    overview: gtk::Grid,
    overview_cards: Rc<Vec<gtk::Box>>,
    /// The portal input session, when the user turned remote input on.
    remote: Rc<RefCell<Option<RemoteInput>>>,
    /// Shown only while no phone is paired; its state follows the link.
    banner: adw::Banner,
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
    bluetooth_value: gtk::Label,
    notif_value: gtk::Label,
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
        let bluetooth = live
            .and_then(|live| live.bluetooth_on)
            .or_else(|| info.and_then(|info| info.bluetooth_on));
        self.bluetooth_value.set_label(&match bluetooth {
            Some(true) => gettext("On"),
            Some(false) => gettext("Off"),
            None => "—".to_owned(),
        });

        let ssid = live.and_then(|live| live.wifi_ssid.clone());
        if plugins.is_enabled(Plugin::Connectivity) {
            self.wifi_value
                .set_label(&wifi_text(wifi_on, ssid.as_deref()));
        } else {
            self.wifi_value.set_label(&off);
        }

        let network = live
            .and_then(|live| live.network_type.clone())
            .or_else(|| info.and_then(|info| info.network_type.clone()));
        let sim = live.and_then(|live| live.sim_name.clone());
        if plugins.is_enabled(Plugin::Connectivity) {
            self.cell_value
                .set_label(&cell_text(sim.as_deref(), network.as_deref()));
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
        } else {
            self.notif_value.set_label(&off);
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
    pub fn new(
        current: Rc<RefCell<Option<Device>>>,
        state: SharedState,
        on_link_changed: Rc<dyn Fn()>,
    ) -> Self {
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
            "No phone paired yet. Pair one on the Link companion page to use notifications, messages, clipboard and calls.",
        ));
        banner.set_button_label(Some(&gettext("Link companion")));
        banner.connect_button_clicked({
            let views = views.clone();
            move |_| views.set_visible_child_name("link")
        });
        banner.set_revealed(true);
        page.append(&banner);

        // Two fixed columns: the cards read as a dashboard instead of one
        // long column, and each card keeps its own edge.
        let grid = gtk::Grid::builder()
            .column_homogeneous(true)
            .column_spacing(12)
            .row_spacing(12)
            .valign(gtk::Align::Start)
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
        let battery_row = gtk::Box::new(gtk::Orientation::Horizontal, 8);
        battery_row.set_halign(gtk::Align::Start);
        battery_row.append(&overview_icon("battery-symbolic"));
        battery_row.append(&battery_value);
        battery_body.append(&battery_row);
        battery_body.append(&battery_state);
        battery_body.append(&battery_bar);

        let (connection_card, connection_body) = card(&gettext("Connection"));
        let wifi_value = gtk::Label::new(Some("—"));
        let cell_value = gtk::Label::new(Some("—"));
        let bluetooth_value = gtk::Label::new(Some("—"));
        connection_body.append(&overview_icon("network-wireless-symbolic"));
        connection_body.append(&value_row(&gettext("Bluetooth"), &bluetooth_value));
        connection_body.append(&value_row(&gettext("Wi-Fi"), &wifi_value));
        connection_body.append(&value_row(&gettext("Cellular"), &cell_value));

        let (notifications_card, notifications_body) = card(&gettext("Notifications"));
        let notif_value = gtk::Label::builder().label("—").xalign(0.0).build();
        notif_value.add_css_class("title-1");
        let notif_row = gtk::Box::new(gtk::Orientation::Horizontal, 8);
        notif_row.set_halign(gtk::Align::Start);
        notif_row.append(&overview_icon("preferences-system-notifications-symbolic"));
        notif_row.append(&notif_value);
        notifications_body.append(&notif_row);
        notifications_body.append(&status_label(&gettext(
            "Active notifications from the phone; open the inbox to dismiss or reply.",
        )));
        notifications_body.append(&footer_spacer());
        notifications_body.append(&overview_button(
            &gettext("Open inbox"),
            &views,
            "notifications",
        ));

        let (clipboard_card, clipboard_body) = card(&gettext("Clipboard"));
        clipboard_body.append(&overview_icon("edit-copy-symbolic"));
        clipboard_body.append(&status_label(&gettext(
            "Two-way text clipboard over the companion link.",
        )));
        clipboard_body.append(&footer_spacer());
        clipboard_body.append(&overview_button(
            &gettext("Open manager"),
            &views,
            "clipboard",
        ));

        let (messages_card, messages_body) = card(&gettext("Messages"));
        messages_body.append(&overview_icon("mail-unread-symbolic"));
        messages_body.append(&status_label(&gettext(
            "Read and send SMS over the companion link.",
        )));
        messages_body.append(&footer_spacer());
        messages_body.append(&overview_button(
            &gettext("Open messages"),
            &views,
            "messages",
        ));

        let (calls_card, calls_body) = card(&gettext("Calls"));
        calls_body.append(&overview_icon("call-start-symbolic"));
        calls_body.append(&status_label(&gettext(
            "Call state and ringer mute over the companion link.",
        )));
        calls_body.append(&footer_spacer());
        calls_body.append(&overview_button(
            &gettext("Open telephony"),
            &views,
            "telephony",
        ));
        let overview_cards = vec![
            battery_card.clone(),
            connection_card.clone(),
            notifications_card.clone(),
            clipboard_card.clone(),
            messages_card.clone(),
            calls_card.clone(),
        ];
        arrange_overview(&grid, &overview_cards, false);

        page.append(&grid);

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
        notif_page_body.append(&status_label(&gettext(
            "Notifications the phone is showing. Dismiss one here to clear it on the phone.",
        )));
        let notif_empty = status_label(&gettext("No notifications on the phone right now."));
        let notif_list = gtk::ListBox::new();
        notif_list.set_selection_mode(gtk::SelectionMode::None);
        notif_page_body.append(&notif_empty);
        notif_page_body.append(&notif_list);

        let notif_actions = gtk::Box::new(gtk::Orientation::Horizontal, 6);
        notif_actions.set_halign(gtk::Align::Start);
        let clear = gtk::Button::with_label(&gettext("Clear all"));
        clear.add_css_class("pill");
        clear.set_sensitive(false);
        clear.set_tooltip_text(Some(&gettext("Companion link required")));
        let refresh = gtk::Button::builder()
            .icon_name("view-refresh-symbolic")
            .tooltip_text(gettext("Ask the phone for its current notifications"))
            .build();
        refresh.add_css_class("flat");
        refresh.set_sensitive(false);
        notif_actions.append(&clear);
        notif_actions.append(&refresh);
        notif_page_body.append(&notif_actions);

        let (clipboard_banner, clipboard_body) =
            sub_page(&views, "clipboard", &gettext("Clipboard Manager"));
        let clipboard_history = Rc::new(RefCell::new(ClipboardHistory::load()));
        let clipboard_status = status_label(&gettext(
            "Texts that pass through Taoot are kept as a list: what the phone copies, what you send, and what you copy again. Every desktop copy is not captured; reading the system clipboard continuously is not reliable on Wayland.",
        ));
        clipboard_body.append(&clipboard_status);

        let clipboard_keep = adw::SwitchRow::builder()
            .title(gettext("Keep history on this computer"))
            .subtitle(gettext(
                "Saved as plain text in the app's config folder. Clipboard text can contain passwords and codes; leave this off to keep the list for this session only.",
            ))
            .active(clipboard_history.borrow().keep())
            .build();
        clipboard_body.append(&clipboard_keep);

        let (clipboard_card, clipboard_card_body) = card(&gettext("History"));
        let clipboard_empty = status_label(&gettext("Nothing captured yet."));
        let clipboard_list = gtk::ListBox::new();
        clipboard_list.set_selection_mode(gtk::SelectionMode::None);
        clipboard_list.add_css_class("boxed-list");
        clipboard_card_body.append(&clipboard_empty);
        clipboard_card_body.append(&clipboard_list);
        clipboard_body.append(&clipboard_card);

        let clipboard_actions = gtk::Box::new(gtk::Orientation::Horizontal, 6);
        clipboard_actions.set_halign(gtk::Align::Start);
        let clipboard_send = gtk::Button::with_label(&gettext("Send clipboard"));
        clipboard_send.add_css_class("pill");
        clipboard_send.set_sensitive(false);
        clipboard_send.set_tooltip_text(Some(&gettext("Companion link required")));
        let clipboard_clear = gtk::Button::with_label(&gettext("Clear history"));
        clipboard_clear.add_css_class("flat");
        clipboard_clear.set_sensitive(false);
        clipboard_actions.append(&clipboard_send);
        clipboard_actions.append(&clipboard_clear);
        clipboard_body.append(&clipboard_actions);

        rebuild_clipboard(
            &clipboard_list,
            &clipboard_empty,
            &clipboard_history,
            &clipboard_clear,
        );

        clipboard_keep.connect_notify_local(Some("active"), {
            let history = Rc::clone(&clipboard_history);
            let status = clipboard_status.clone();
            move |row, _| {
                let keep = row.is_active();
                history.borrow_mut().set_keep(keep);
                status.set_label(&if keep {
                    gettext("History will be saved on this computer.")
                } else {
                    gettext("History is kept for this session only.")
                });
            }
        });

        let (messages_banner, messages_body) =
            sub_page_fitted(&views, "messages", &gettext("Messages"));
        let messages_stack = gtk::Stack::new();
        messages_stack.set_vexpand(true);

        let conversations_view = gtk::Box::new(gtk::Orientation::Vertical, 10);
        let conversations_status = status_label(&gettext(
            "Conversations from the phone. Open one to read the thread and reply.",
        ));
        let conversations_empty = status_label(&gettext("No messages on the phone yet."));
        let conversations_list = gtk::ListBox::new();
        conversations_list.set_selection_mode(gtk::SelectionMode::None);
        let conversations_refresh = gtk::Button::with_label(&gettext("Refresh"));
        conversations_refresh.add_css_class("pill");
        conversations_refresh.set_halign(gtk::Align::Start);
        conversations_refresh.set_sensitive(false);
        conversations_refresh.set_tooltip_text(Some(&gettext("Companion link required")));
        conversations_view.set_vexpand(true);
        conversations_view.append(&conversations_status);
        conversations_view.append(&conversations_empty);
        let conversations_scroller = gtk::ScrolledWindow::builder()
            .hscrollbar_policy(gtk::PolicyType::Never)
            .vexpand(true)
            .child(&conversations_list)
            .build();
        conversations_view.append(&conversations_scroller);
        conversations_view.append(&conversations_refresh);
        messages_stack.add_named(&conversations_view, Some("conversations"));

        let thread_view = gtk::Box::new(gtk::Orientation::Vertical, 10);
        thread_view.set_vexpand(true);
        let thread_header = gtk::Box::new(gtk::Orientation::Horizontal, 6);
        let thread_back = gtk::Button::builder()
            .icon_name("go-previous-symbolic")
            .tooltip_text(gettext("Back to conversations"))
            .build();
        thread_back.add_css_class("flat");
        let thread_title = gtk::Label::builder()
            .label(gettext("Conversation"))
            .xalign(0.0)
            .ellipsize(gtk::pango::EllipsizeMode::End)
            .hexpand(true)
            .build();
        thread_title.add_css_class("title-3");
        thread_header.append(&thread_back);
        thread_header.append(&thread_title);
        thread_view.append(&thread_header);
        let thread_note = gtk::Label::builder()
            .label("")
            .xalign(0.0)
            .wrap(true)
            .visible(false)
            .build();
        thread_note.add_css_class("dim-label");
        thread_note.add_css_class("caption");
        thread_view.append(&thread_note);

        let thread_scroller = gtk::ScrolledWindow::builder()
            .hscrollbar_policy(gtk::PolicyType::Never)
            .vexpand(true)
            .min_content_height(240)
            .build();
        let thread_messages = gtk::Box::new(gtk::Orientation::Vertical, 6);
        thread_scroller.set_child(Some(&thread_messages));
        thread_view.append(&thread_scroller);

        let compose = gtk::Box::new(gtk::Orientation::Horizontal, 6);
        let compose_entry = gtk::Entry::builder()
            .placeholder_text(gettext("Message"))
            .hexpand(true)
            .build();
        compose_entry.update_property(&[gtk::accessible::Property::Label(&gettext("Message"))]);
        let compose_send = gtk::Button::with_label(&gettext("Send"));
        compose_send.add_css_class("pill");
        compose_send.set_sensitive(false);
        compose_send.set_tooltip_text(Some(&gettext("Open a conversation first")));
        compose.append(&compose_entry);
        compose.append(&compose_send);
        thread_view.append(&compose);
        let compose_note = gtk::Label::builder()
            .label("")
            .xalign(0.0)
            .wrap(true)
            .visible(false)
            .build();
        compose_note.add_css_class("dim-label");
        compose_note.add_css_class("caption");
        thread_view.append(&compose_note);
        messages_stack.add_named(&thread_view, Some("thread"));

        messages_body.append(&messages_stack);

        let (telephony_banner, telephony_body) =
            sub_page(&views, "telephony", &gettext("Telephony"));
        let (call_card, call_body) = card(&gettext("Call"));
        let call_state = gtk::Label::builder()
            .label(gettext("No call in progress."))
            .xalign(0.0)
            .wrap(true)
            .build();
        call_state.add_css_class("title-3");
        call_body.append(&call_state);
        let call_mute = gtk::Button::with_label(&gettext("Mute ringer"));
        call_mute.add_css_class("pill");
        call_mute.set_halign(gtk::Align::Start);
        call_mute.set_sensitive(false);
        call_mute.set_tooltip_text(Some(&gettext("No call in progress")));
        call_body.append(&call_mute);
        telephony_body.append(&call_card);
        telephony_body.append(&status_label(&gettext(
            "Calls reported by the phone appear here, and Mute ringer silences an incoming call.",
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
            "No phones found yet. Open KDE Connect on the phone and keep both devices on the same Wi-Fi. If GSConnect or KDE Connect is running on this computer, disable it while pairing: the phone keeps one companion link busy.",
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

        // Some access points drop the discovery broadcast. A phone's address
        // typed once is then enough: Taoot keeps announcing to it directly
        // and remembers it for the rest of the session.
        let connect_row = gtk::Box::new(gtk::Orientation::Horizontal, 6);
        connect_row.set_margin_top(6);
        let connect_address = gtk::Entry::builder()
            .placeholder_text(gettext("Phone IP address"))
            .hexpand(true)
            .build();
        connect_address.update_property(&[gtk::accessible::Property::Label(&gettext(
            "Phone IP address",
        ))]);
        let connect_button = gtk::Button::with_label(&gettext("Connect"));
        connect_button.add_css_class("pill");
        connect_row.append(&connect_address);
        connect_row.append(&connect_button);
        devices_body.append(&connect_row);
        devices_body.append(&status_label(&gettext(
            "If the phone never appears, type its Wi-Fi address: some networks block discovery broadcasts.",
        )));

        connect_button.connect_clicked({
            let shared_link = Rc::clone(&shared_link);
            let status = link_page_status.clone();
            let entry = connect_address.clone();
            move |_| {
                let Some(link) = shared_link.borrow().clone() else {
                    status.set_label(&gettext("The companion link is unavailable."));
                    return;
                };
                match entry.text().trim().parse::<std::net::Ipv4Addr>() {
                    Ok(address) => {
                        link.announce_to(address);
                        status.set_label(&format!("{} {address} ...", gettext("Asking")));
                    }
                    Err(_) => status.set_label(&gettext(
                        "Enter the phone's IPv4 address, for example 192.0.2.23.",
                    )),
                }
            }
        });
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
            bluetooth_value: bluetooth_value.clone(),
            notif_value: notif_value.clone(),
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

        // An already-paired phone does not need the "pair one" banner; the
        // Link is created after the banner, so decide once it exists.
        if let Some(link) = &link {
            banner.set_revealed(link.trusted().is_empty());
        }

        let notifications: Rc<RefCell<Vec<Notification>>> = Rc::new(RefCell::new(Vec::new()));
        let remote: Rc<RefCell<Option<RemoteInput>>> = Rc::new(RefCell::new(None));
        // Presentation has no dialog of its own; start the portal session on
        // the first presenter packet, once, so the consent dialog appears then.
        let remote_auto_tried = Rc::new(Cell::new(false));
        if link.is_some() {
            refresh.set_sensitive(true);
            clear.set_tooltip_text(Some(&gettext("Dismiss every notification on the phone")));
            clipboard_send.set_sensitive(true);
            clipboard_send
                .set_tooltip_text(Some(&gettext("Put this computer's clipboard on the phone")));
        }

        let threads: Rc<RefCell<HashMap<i64, Vec<SmsMessage>>>> =
            Rc::new(RefCell::new(HashMap::new()));
        let current_thread: Rc<Cell<i64>> = Rc::new(Cell::new(-1));
        // The thread a request_conversation batch is expected for; -1 when
        // none is pending. A batch that touches it redraws the open thread
        // even when every message is already known from the thread list.
        let thread_loading: Rc<Cell<i64>> = Rc::new(Cell::new(-1));

        if link.is_some() {
            conversations_refresh.set_sensitive(true);
            conversations_refresh
                .set_tooltip_text(Some(&gettext("Ask the phone for its conversations")));
        }

        conversations_refresh.connect_clicked({
            let link = link.clone();
            let status = conversations_status.clone();
            move |_| {
                let Some(link) = &link else {
                    return;
                };
                link.request_conversations();
                let asking = gettext("Asking the phone for conversations…");
                status.set_label(&asking);
                // A link that says connected can still be silent (the phone
                // may have replaced it); do not leave the request status
                // hanging forever.
                let status = status.clone();
                glib::timeout_add_seconds_local_once(10, move || {
                    if status.text() == asking {
                        status.set_label(&gettext(
                            "The phone did not answer. Check that KDE Connect is connected on it.",
                        ));
                    }
                });
            }
        });

        thread_back.connect_clicked({
            let stack = messages_stack.clone();
            let current_thread = Rc::clone(&current_thread);
            let send = compose_send.clone();
            let entry = compose_entry.clone();
            let note = compose_note.clone();
            move |_| {
                current_thread.set(-1);
                update_composer(&send, &entry, &note, None);
                entry.set_text("");
                stack.set_visible_child_name("conversations");
            }
        });

        compose_send.connect_clicked({
            let link = link.clone();
            let threads = Rc::clone(&threads);
            let current_thread = Rc::clone(&current_thread);
            let thread_loading = Rc::clone(&thread_loading);
            let entry = compose_entry.clone();
            let list = conversations_list.clone();
            let empty = conversations_empty.clone();
            let thread_box = thread_messages.clone();
            let thread_scroller = thread_scroller.clone();
            let title = thread_title.clone();
            let stack_for_rebuild = messages_stack.clone();
            let send_for_rebuild = compose_send.clone();
            let entry_for_rebuild = compose_entry.clone();
            let compose_note_for_rebuild = compose_note.clone();
            let thread_note_for_rebuild = thread_note.clone();
            move |_| {
                let body = entry.text().trim().to_owned();
                let thread_id = current_thread.get();
                if body.is_empty() || thread_id < 0 {
                    return;
                }
                let Some(link) = &link else {
                    return;
                };
                let Some(latest) = threads
                    .borrow()
                    .get(&thread_id)
                    .and_then(|messages| messages.last())
                    .cloned()
                else {
                    return;
                };
                let Some(address) = latest.reply_number().map(str::to_owned) else {
                    update_composer(
                        &send_for_rebuild,
                        &entry_for_rebuild,
                        &compose_note_for_rebuild,
                        Some(&latest),
                    );
                    return;
                };

                link.send_sms(&address, &body, latest.subscription_id);

                if let Some(messages) = threads.borrow_mut().get_mut(&thread_id) {
                    messages.push(SmsMessage {
                        thread_id,
                        body: body.clone(),
                        addresses: latest.addresses.clone(),
                        date: glib::real_time().saturating_mul(1000),
                        kind: 2,
                        read: true,
                        subscription_id: latest.subscription_id,
                        event: 1,
                        attachments: Vec::new(),
                    });
                }
                entry.set_text("");
                rebuild_thread(
                    &thread_box,
                    &thread_scroller,
                    &title,
                    &threads.borrow(),
                    thread_id,
                );
                rebuild_conversations(
                    &list,
                    &empty,
                    &threads.borrow(),
                    Some(link),
                    &stack_for_rebuild,
                    &current_thread,
                    &thread_loading,
                    &send_for_rebuild,
                    &entry_for_rebuild,
                    &title,
                    &thread_box,
                    &thread_scroller,
                    &compose_note_for_rebuild,
                    &thread_note_for_rebuild,
                );
            }
        });

        rebuild_conversations(
            &conversations_list,
            &conversations_empty,
            &threads.borrow(),
            link.as_ref(),
            &messages_stack,
            &current_thread,
            &thread_loading,
            &compose_send,
            &compose_entry,
            &thread_title,
            &thread_messages,
            &thread_scroller,
            &compose_note,
            &thread_note,
        );

        call_mute.connect_clicked({
            let link = link.clone();
            let state = call_state.clone();
            let mute = call_mute.clone();
            move |_| {
                if let Some(link) = &link {
                    link.mute_ringer();
                    state.set_label(&gettext("Ringer muted."));
                    mute.set_sensitive(false);
                    mute.set_tooltip_text(Some(&gettext("Ringer muted")));
                }
            }
        });

        clipboard_send.connect_clicked({
            let link = link.clone();
            let status = clipboard_status.clone();
            let root = root.clone();
            let history = Rc::clone(&clipboard_history);
            let list = clipboard_list.clone();
            let empty = clipboard_empty.clone();
            let clear = clipboard_clear.clone();
            move |_| {
                let Some(link) = &link else {
                    return;
                };
                let link = Rc::clone(link);
                let status = status.clone();
                let root = root.clone();
                let history = Rc::clone(&history);
                let list = list.clone();
                let empty = empty.clone();
                let clear = clear.clone();
                root.clipboard()
                    .read_text_async(None::<&gtk::gio::Cancellable>, move |result| match result {
                        Ok(Some(text)) if !text.is_empty() => {
                            link.send_clipboard(text.as_str());
                            history.borrow_mut().add(&text, ClipboardSource::Computer);
                            refresh_clipboard(&list, &empty, &history, &clear);
                            status.set_label(&gettext("Clipboard sent to the phone."));
                        }
                        Ok(_) => status
                            .set_label(&gettext("There is no text on this computer's clipboard.")),
                        Err(_) => status.set_label(&gettext("Could not read the clipboard.")),
                    });
            }
        });

        clipboard_clear.connect_clicked({
            let history = Rc::clone(&clipboard_history);
            let list = clipboard_list.clone();
            let empty = clipboard_empty.clone();
            let clear = clipboard_clear.clone();
            let status = clipboard_status.clone();
            move |_| {
                history.borrow_mut().clear();
                refresh_clipboard(&list, &empty, &history, &clear);
                status.set_label(&gettext("Clipboard history cleared."));
            }
        });

        clear.connect_clicked({
            let link = link.clone();
            let notifications = Rc::clone(&notifications);
            let list = notif_list.clone();
            let empty = notif_empty.clone();
            let widgets = live_widgets.clone();
            let live = Rc::clone(&live);
            let info = Rc::clone(&info);
            let plugins = Rc::clone(&plugins);
            move |_| {
                if !plugins.borrow().is_enabled(Plugin::Notifications) {
                    return;
                }
                if let Some(link) = &link {
                    for notification in notifications.borrow().iter() {
                        link.dismiss_notification(&notification.id);
                    }
                }
                notifications.borrow_mut().clear();
                refresh_notifications(
                    &list,
                    &empty,
                    &notifications,
                    link.as_ref(),
                    &widgets,
                    &live,
                    &info,
                    &plugins,
                );
            }
        });

        refresh.connect_clicked({
            let link = link.clone();
            move |_| {
                if let Some(link) = &link {
                    link.request_notifications();
                }
            }
        });

        rebuild_notifications(
            &notif_list,
            &notif_empty,
            &notifications,
            link.as_ref(),
            &live_widgets,
            &live,
            &info,
            &plugins,
        );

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
            let notifications = Rc::clone(&notifications);
            let notif_list = notif_list.clone();
            let notif_empty = notif_empty.clone();
            let notif_clear = clear.clone();
            let clipboard_history = Rc::clone(&clipboard_history);
            let clipboard_list = clipboard_list.clone();
            let clipboard_empty = clipboard_empty.clone();
            let clipboard_clear = clipboard_clear.clone();
            let clipboard_status = clipboard_status.clone();
            let clipboard_root = root.clone();
            let phone_root = root.clone();
            let link_status_for_events = link_status.clone();
            let remote = Rc::clone(&remote);
            let remote_auto_tried = Rc::clone(&remote_auto_tried);
            let call_state = call_state.clone();
            let call_mute = call_mute.clone();
            let threads = Rc::clone(&threads);
            let current_thread = Rc::clone(&current_thread);
            let conversations_list = conversations_list.clone();
            let conversations_empty = conversations_empty.clone();
            let conversations_status = conversations_status.clone();
            let messages_stack = messages_stack.clone();
            let compose_send = compose_send.clone();
            let compose_entry = compose_entry.clone();
            let thread_title = thread_title.clone();
            let thread_messages = thread_messages.clone();
            let thread_scroller = thread_scroller.clone();
            let notice: Rc<RefCell<Option<String>>> = Rc::new(RefCell::new(None));
            let open_requests: Rc<RefCell<Vec<String>>> = Rc::new(RefCell::new(Vec::new()));
            let banner = banner.clone();
            let link = link.clone();
            let last_sms_rebuild: Rc<Cell<Option<std::time::Instant>>> = Rc::new(Cell::new(None));
            let window_root = root.clone();

            glib::spawn_future_local(async move {
                while let Ok(event) = link_receiver.recv().await {
                    match event {
                        LinkEvent::Peer(peer) => {
                            // GSConnect also announces this computer; only
                            // phones and tablets belong on this page.
                            if !matches!(
                                peer.identity.device_type,
                                DeviceType::Phone | DeviceType::Tablet
                            ) {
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
                        LinkEvent::Pairing {
                            device_name,
                            verification_key,
                        } => {
                            *notice.borrow_mut() = Some(format!(
                                "{} {device_name} · {} {verification_key}",
                                gettext("Waiting for"),
                                gettext("verification key")
                            ));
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
                            on_link_changed();
                            phone_root.set_visible_child_name("content");
                            if link_status_for_events.text() == "—"
                                || link_status_for_events.text().starts_with("Companion")
                            {
                                link_status_for_events
                                    .set_label(&gettext("Companion link · Wi-Fi"));
                            }
                            *notice.borrow_mut() = None;
                            banner.set_revealed(false);
                        }
                        LinkEvent::Disconnected { device_id } => {
                            if let Some(session) = remote.borrow_mut().take() {
                                session.stop();
                            }
                            connected.borrow_mut().retain(|id| *id != device_id);
                            if connected.borrow().is_empty() {
                                link_connected.set(false);
                                on_link_changed();
                                if link_status_for_events.text().starts_with("Companion") {
                                    link_status_for_events.set_label(&gettext(
                                        "Companion link · waiting for the phone",
                                    ));
                                }
                            }
                        }
                        LinkEvent::Unpaired { device_id } => {
                            trusted.borrow_mut().retain(|device| device.id != device_id);
                            connected.borrow_mut().retain(|id| *id != device_id);
                            link_connected.set(false);
                            on_link_changed();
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
                        LinkEvent::CommandSetup { .. } => {
                            // The phone asked to configure the commands it
                            // may run here (KDE's RunCommand `setup`).
                            if let Some(app) = gtk::gio::Application::default() {
                                app.activate_action("commands", None);
                            }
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
                        LinkEvent::Sms { messages, .. } => {
                            let now_ms = glib::real_time().saturating_mul(1000);
                            let open_thread = current_thread.get();
                            let touches_open = open_thread >= 0
                                && messages
                                    .iter()
                                    .any(|message| message.thread_id == open_thread);
                            let mut added = false;
                            {
                                let mut known = threads.borrow_mut();
                                for message in messages {
                                    let entry = known.entry(message.thread_id).or_default();
                                    if entry.iter().any(|other| {
                                        other.date == message.date
                                            && other.body == message.body
                                            && other.kind == message.kind
                                    }) {
                                        continue;
                                    }
                                    // Only a genuinely new message deserves a
                                    // desktop notification; the phone also
                                    // sends old unread ones on request.
                                    if !message.read
                                        && message.is_incoming()
                                        && now_ms.saturating_sub(message.date) < 10 * 60 * 1000
                                    {
                                        let notification =
                                            gtk::gio::Notification::new(&gettext("New message"));
                                        notification.set_body(Some(&format!(
                                            "{}: {}",
                                            message
                                                .address()
                                                .unwrap_or_else(|| gettext("Unknown number")),
                                            message.body
                                        )));
                                        if let Some(app) = gtk::gio::Application::default() {
                                            app.send_notification(
                                                Some("kdeconnect-sms"),
                                                &notification,
                                            );
                                        }
                                    }
                                    entry.push(message);
                                    entry.sort_by_key(|message| message.date);
                                    added = true;
                                }
                            }

                            // A bulk request can deliver hundreds of packets in
                            // a burst; rebuild at most a few times per second.
                            let now = std::time::Instant::now();
                            let due = last_sms_rebuild.get().is_none_or(|last| {
                                now.duration_since(last) >= std::time::Duration::from_millis(400)
                            });
                            // Any response means the request finished, even if
                            // it added nothing new.
                            if touches_open {
                                // The answer to request_conversation may only
                                // repeat messages the list already had; the
                                // thread still has to replace its loading line.
                                thread_loading.set(-1);
                                conversations_status
                                    .set_label(&gettext("Conversation loaded from the phone."));
                                rebuild_thread(
                                    &thread_messages,
                                    &thread_scroller,
                                    &thread_title,
                                    &threads.borrow(),
                                    open_thread,
                                );
                            } else {
                                conversations_status.set_label(&gettext(
                                    "Conversations from the phone. Open one to read the thread and reply.",
                                ));
                            }
                            if added && due {
                                last_sms_rebuild.set(Some(now));
                                rebuild_conversations(
                                    &conversations_list,
                                    &conversations_empty,
                                    &threads.borrow(),
                                    link.as_ref(),
                                    &messages_stack,
                                    &current_thread,
                                    &thread_loading,
                                    &compose_send,
                                    &compose_entry,
                                    &thread_title,
                                    &thread_messages,
                                    &thread_scroller,
                                    &compose_note,
                                    &thread_note,
                                );
                            }
                        }
                        LinkEvent::Call { call, .. } => {
                            let caller = call
                                .caller()
                                .map(str::to_owned)
                                .unwrap_or_else(|| gettext("Unknown number"));
                            if call.cancelled {
                                call_state.set_label(&gettext("No call in progress."));
                                call_mute.set_sensitive(false);
                                call_mute.set_tooltip_text(Some(&gettext("No call in progress")));
                            } else {
                                match call.event {
                                    Some(crate::core::kdeconnect::plugins::CallEvent::Ringing) => {
                                        call_state.set_label(&format!(
                                            "{} {caller}",
                                            gettext("Incoming call from")
                                        ));
                                        call_mute.set_sensitive(link.is_some());
                                        call_mute
                                            .set_tooltip_text(Some(&gettext("Silence the ringer")));
                                        let notification =
                                            gtk::gio::Notification::new(&gettext("Incoming call"));
                                        notification.set_body(Some(&caller));
                                        if let Some(app) = gtk::gio::Application::default() {
                                            app.send_notification(
                                                Some("kdeconnect-call"),
                                                &notification,
                                            );
                                        }
                                    }
                                    Some(crate::core::kdeconnect::plugins::CallEvent::Talking) => {
                                        call_state.set_label(&format!(
                                            "{} {caller}",
                                            gettext("In call with")
                                        ));
                                        call_mute.set_sensitive(false);
                                        call_mute.set_tooltip_text(Some(&gettext(
                                            "The call is already answered",
                                        )));
                                    }
                                    Some(
                                        crate::core::kdeconnect::plugins::CallEvent::MissedCall,
                                    ) => {
                                        call_state.set_label(&format!(
                                            "{} {caller}",
                                            gettext("Missed call from")
                                        ));
                                        call_mute.set_sensitive(false);
                                        call_mute.set_tooltip_text(Some(&gettext(
                                            "No call in progress",
                                        )));
                                        let notification =
                                            gtk::gio::Notification::new(&gettext("Missed call"));
                                        notification.set_body(Some(&caller));
                                        if let Some(app) = gtk::gio::Application::default() {
                                            app.send_notification(
                                                Some("kdeconnect-call"),
                                                &notification,
                                            );
                                        }
                                    }
                                    None => {}
                                }
                            }
                        }
                        LinkEvent::Clipboard { content, .. } => {
                            clipboard_history
                                .borrow_mut()
                                .add(&content, ClipboardSource::Phone);
                            refresh_clipboard(
                                &clipboard_list,
                                &clipboard_empty,
                                &clipboard_history,
                                &clipboard_clear,
                            );
                            clipboard_root.clipboard().set_text(&content);
                            clipboard_status.set_label(&gettext(
                                "Copied text from the phone to this computer.",
                            ));
                        }
                        LinkEvent::Mousepad { events, .. } => {
                            if remote.borrow().is_none()
                                && !remote_auto_tried.get()
                                && shared_plugins.borrow().is_enabled(Plugin::Presentation)
                            {
                                remote_auto_tried.set(true);
                                let (sender, _receiver) = async_channel::unbounded();
                                *remote.borrow_mut() = Some(RemoteInput::start(sender));
                            }
                            if let Some(session) = remote.borrow().as_ref() {
                                session.send(events);
                            }
                        }
                        LinkEvent::Notification { update, .. } => {
                            {
                                let mut known = notifications.borrow_mut();
                                match update {
                                    NotificationUpdate::Posted(notification) => {
                                        match known
                                            .iter_mut()
                                            .find(|other| other.id == notification.id)
                                        {
                                            Some(other) => *other = notification,
                                            None => known.push(notification),
                                        }
                                        // Newest first, the way the phone shows them.
                                        known.sort_by_key(|notification| {
                                            std::cmp::Reverse(notification.time.unwrap_or(0))
                                        });
                                    }
                                    NotificationUpdate::Cancelled { id } => {
                                        known.retain(|notification| notification.id != id);
                                    }
                                }
                            }
                            {
                                let mut slot = live.borrow_mut();
                                let entry = slot.get_or_insert_with(LiveInfo::default);
                                entry.notification_count =
                                    Some(notifications.borrow().len() as u32);
                            }
                            refresh_notifications(
                                &notif_list,
                                &notif_empty,
                                &notifications,
                                link.as_ref(),
                                &widgets,
                                &live,
                                &info,
                                &shared_plugins,
                            );
                            notif_clear.set_sensitive(!notifications.borrow().is_empty());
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
            link_handle: shared_link,
            overview: grid,
            overview_cards: Rc::new(overview_cards),
            remote: Rc::clone(&remote),
            banner,
            pages,
        }
    }

    /// Re-flow the overview for the window width. Called by the window's
    /// compact breakpoint.
    pub fn set_narrow(&self, narrow: bool) {
        arrange_overview(&self.overview, &self.overview_cards, narrow);
    }

    /// Remote input needs the plugin on and a connected phone.
    pub fn remote_input_available(&self) -> bool {
        self.plugins.borrow().is_enabled(Plugin::RemoteInput)
            && self._link.as_ref().is_some_and(|link| link.connected())
    }

    pub fn remote_input_active(&self) -> bool {
        self.remote.borrow().is_some()
    }

    /// Ask the portal for pointer + keyboard access. The caller watches the
    /// status channel; `Ready` means events are being injected.
    pub fn start_remote_input(&self, status: async_channel::Sender<SessionStatus>) -> bool {
        if !self.remote_input_available() {
            return false;
        }
        self.stop_remote_input();
        *self.remote.borrow_mut() = Some(RemoteInput::start(status));
        true
    }

    pub fn stop_remote_input(&self) {
        if let Some(session) = self.remote.borrow_mut().take() {
            session.stop();
        }
    }

    /// The running companion link, if it started. Needed by the transfers
    /// dialog for the Wi-Fi route.
    pub fn link(&self) -> Option<Rc<Link>> {
        self.link_handle.borrow().clone()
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

    /// Push the offered commands to every connected phone after the Commands
    /// dialog changed them.
    pub fn publish_commands(&self) {
        if let Some(link) = &self._link {
            link.publish_commands();
        }
    }

    /// Re-read the shared live state; called on selection, on every poll and
    /// when the plugin switches change.
    pub fn refresh(&self) {
        if !self.remote_input_available() {
            self.stop_remote_input();
        }
        // The banner is about pairing, not about the current tab: hide it as
        // soon as a phone is trusted, wherever the event loop is.
        let paired = self
            ._link
            .as_ref()
            .is_some_and(|link| !link.trusted().is_empty());
        self.banner.set_revealed(!paired);

        let device = self.current.borrow().clone();
        let ready = device
            .as_ref()
            .is_some_and(|device| device.state == DeviceState::Ready);
        let on_link = self.views.visible_child_name().as_deref() == Some("link");
        // A paired or connected companion link is enough for the Phone tab:
        // adb is only needed for mirroring, transfers and the console.
        let linked = self
            ._link
            .as_ref()
            .is_some_and(|link| link.connected() || !link.trusted().is_empty());
        self.root
            .set_visible_child_name(if ready || linked || on_link {
                "content"
            } else {
                "placeholder"
            });
        if !ready {
            if let Some(link) = &self._link {
                self.link_status.set_label(&if link.connected() {
                    gettext("Companion link · Wi-Fi")
                } else if !link.trusted().is_empty() {
                    gettext("Companion link · waiting for the phone")
                } else {
                    "—".to_owned()
                });
            }
            // The content stays where it is: a phone that is briefly offline
            // should not throw the user out of the page they were reading.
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
    sub_page_inner(views, name, title, false)
}

/// The same chrome, but the page fills the window instead of scrolling as one
/// block. Messages needs this: the thread list keeps its own scroll area and
/// the composer stays at the bottom instead of sitting after a 6000 px thread.
fn sub_page_fitted(views: &gtk::Stack, name: &str, title: &str) -> (adw::Banner, gtk::Box) {
    sub_page_inner(views, name, title, true)
}

fn sub_page_inner(
    views: &gtk::Stack,
    name: &str,
    title: &str,
    fitted: bool,
) -> (adw::Banner, gtk::Box) {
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
    if fitted {
        page.set_vexpand(true);
        body.set_vexpand(true);
        clamp.set_vexpand(true);
        views.add_named(&clamp, Some(name));
    } else {
        let scrolled = gtk::ScrolledWindow::builder()
            .hscrollbar_policy(gtk::PolicyType::Never)
            .vexpand(true)
            .child(&clamp)
            .build();
        views.add_named(&scrolled, Some(name));
    }

    (banner, body)
}

/// A pairing request from the phone, shown before anything is pinned.
struct PairRequest {
    device_id: String,
    device_name: String,
    fingerprint: String,
    verification_key: String,
}

/// One row per SMS thread, newest first. Opening a row asks the phone for
/// the thread and switches the page to the message view.
#[allow(clippy::too_many_arguments)]
/// Keep the thread header and the composer honest about what can be sent.
/// Business chats, brand sender IDs and group threads get a visible reason
/// instead of a Send button that would fail on the phone.
fn update_composer(
    send: &gtk::Button,
    entry: &gtk::Entry,
    note: &gtk::Label,
    latest: Option<&SmsMessage>,
) {
    let (enabled, reason) = match latest {
        None => (None, gettext("Open a conversation first")),
        Some(message) => match message.reply_number() {
            Some(_) => (Some(()), String::new()),
            None if message.is_business_chat() => (
                None,
                gettext("This is an RCS business chat. Reply from the phone's Messages app."),
            ),
            None => (
                None,
                gettext("This conversation cannot receive a reply from here."),
            ),
        },
    };

    entry.set_sensitive(enabled.is_some());
    send.set_sensitive(enabled.is_some());
    if enabled.is_some() {
        entry.set_tooltip_text(None);
        if let Some(number) = latest.and_then(SmsMessage::reply_number) {
            send.set_tooltip_text(Some(&format!("{} {number}", gettext("Send to"))));
        }
    } else {
        entry.set_tooltip_text(Some(&reason));
        send.set_tooltip_text(Some(&reason));
    }
    note.set_label(&reason);
    note.set_visible(!reason.is_empty());
}

#[allow(clippy::too_many_arguments)]
fn rebuild_conversations(
    list: &gtk::ListBox,
    empty: &gtk::Label,
    threads: &HashMap<i64, Vec<SmsMessage>>,
    link: Option<&Rc<Link>>,
    stack: &gtk::Stack,
    current_thread: &Rc<Cell<i64>>,
    thread_loading: &Rc<Cell<i64>>,
    send: &gtk::Button,
    entry: &gtk::Entry,
    thread_title: &gtk::Label,
    thread_box: &gtk::Box,
    thread_scroller: &gtk::ScrolledWindow,
    compose_note: &gtk::Label,
    thread_note: &gtk::Label,
) {
    while let Some(child) = list.first_child() {
        list.remove(&child);
    }

    let mut latest: Vec<(i64, &SmsMessage)> = threads
        .iter()
        .filter_map(|(thread_id, messages)| messages.last().map(|message| (*thread_id, message)))
        .collect();
    latest.sort_by_key(|(_, message)| std::cmp::Reverse(message.date));
    empty.set_visible(latest.is_empty());
    list.set_visible(!latest.is_empty());

    for (thread_id, message) in latest {
        let address = message
            .peer_label()
            .unwrap_or_else(|| gettext("Unknown number"));

        let button = gtk::Button::new();
        button.add_css_class("flat");
        let content = gtk::Box::new(gtk::Orientation::Horizontal, 12);
        content.set_margin_top(8);
        content.set_margin_bottom(8);
        content.set_margin_start(12);
        content.set_margin_end(12);

        let text = gtk::Box::new(gtk::Orientation::Vertical, 2);
        text.set_hexpand(true);
        let title = gtk::Label::builder()
            .label(&address)
            .xalign(0.0)
            .ellipsize(gtk::pango::EllipsizeMode::End)
            .build();
        title.add_css_class("heading");
        let preview = gtk::Label::builder()
            .label(sms_preview(message))
            .xalign(0.0)
            .ellipsize(gtk::pango::EllipsizeMode::End)
            .build();
        preview.add_css_class("dim-label");
        text.append(&title);
        text.append(&preview);

        let date = gtk::Label::builder()
            .label(format_sms_date(message.date))
            .xalign(1.0)
            .build();
        date.add_css_class("dim-label");
        date.add_css_class("caption");

        let avatar = adw::Avatar::new(36, Some(address.as_str()), true);
        avatar.set_valign(gtk::Align::Center);
        content.append(&avatar);
        content.append(&text);
        content.append(&date);
        button.set_child(Some(&content));

        button.connect_clicked({
            let link = link.cloned();
            let stack = stack.clone();
            let current_thread = Rc::clone(current_thread);
            let thread_loading = Rc::clone(thread_loading);
            let send = send.clone();
            let entry = entry.clone();
            let thread_title = thread_title.clone();
            let thread_box = thread_box.clone();
            let thread_scroller = thread_scroller.clone();
            let address = address.clone();
            let note = compose_note.clone();
            let header_note = thread_note.clone();
            let entry = entry.clone();
            let latest = message.clone();
            move |_| {
                current_thread.set(thread_id);
                thread_title.set_label(&address);
                let business = latest.is_business_chat();
                header_note.set_label(&if business {
                    gettext(
                        "RCS business chat. Text and images arrive from the phone; replies go from the phone's Messages app.",
                    )
                } else {
                    String::new()
                });
                header_note.set_visible(business);
                update_composer(&send, &entry, &note, Some(&latest));
                while let Some(child) = thread_box.first_child() {
                    thread_box.remove(&child);
                }
                thread_box.append(&status_label(&gettext("Loading conversation…")));
                let scroll = thread_scroller.clone();
                glib::idle_add_local_once(move || {
                    let adjustment = scroll.vadjustment();
                    adjustment.set_value(adjustment.upper());
                });
                if send.is_sensitive() {
                    entry.grab_focus();
                }
                thread_loading.set(thread_id);
                if let Some(link) = &link {
                    link.request_conversation(thread_id);
                }
                // A silent link must not leave "Loading conversation..."
                // forever; the phone replies in well under a second.
                let box_for_timeout = thread_box.clone();
                let current_for_timeout = Rc::clone(&current_thread);
                let state_for_timeout = Rc::clone(&thread_loading);
                glib::timeout_add_seconds_local_once(10, move || {
                    if state_for_timeout.get() == thread_id
                        && current_for_timeout.get() == thread_id
                    {
                        state_for_timeout.set(-1);
                        while let Some(child) = box_for_timeout.first_child() {
                            box_for_timeout.remove(&child);
                        }
                        box_for_timeout.append(&status_label(&gettext(
                            "The phone did not answer. Check that KDE Connect is connected on it.",
                        )));
                    }
                });
                stack.set_visible_child_name("thread");
            }
        });

        let row = gtk::ListBoxRow::new();
        row.add_css_class("card");
        row.set_margin_bottom(8);
        row.set_child(Some(&button));
        list.append(&row);
    }
}

/// Draw one thread. Incoming messages sit on the left, sent ones on the
/// right, like the phone's own messaging app.
fn rebuild_thread(
    thread_box: &gtk::Box,
    scroller: &gtk::ScrolledWindow,
    title: &gtk::Label,
    threads: &HashMap<i64, Vec<SmsMessage>>,
    thread_id: i64,
) {
    while let Some(child) = thread_box.first_child() {
        thread_box.remove(&child);
    }

    let Some(messages) = threads.get(&thread_id) else {
        thread_box.append(&status_label(&gettext("No messages in this conversation.")));
        return;
    };
    if let Some(address) = messages.first().and_then(SmsMessage::peer_label) {
        title.set_label(&address);
    }

    // A centered month heading whenever the conversation crosses a month,
    // like the phone's own messaging app.
    let mut current_month = String::new();
    for message in messages {
        let month = format_sms_month(message.date);
        if month != current_month {
            current_month = month.clone();
            let separator = gtk::Label::builder()
                .label(&month)
                .halign(gtk::Align::Center)
                .hexpand(true)
                .margin_top(10)
                .margin_bottom(4)
                .build();
            separator.add_css_class("dim-label");
            separator.add_css_class("caption");
            thread_box.append(&separator);
        }

        let incoming = message.is_incoming();
        let bubble = gtk::Box::new(gtk::Orientation::Vertical, 0);
        bubble.set_halign(if incoming {
            gtk::Align::Start
        } else {
            gtk::Align::End
        });
        bubble.add_css_class("card");
        bubble.set_margin_top(2);
        bubble.set_margin_bottom(2);
        // A .card box has no padding of its own; without this the text sits
        // flush against the rounded edge.
        let inner = gtk::Box::new(gtk::Orientation::Vertical, 2);
        inner.set_margin_top(8);
        inner.set_margin_bottom(8);
        inner.set_margin_start(12);
        inner.set_margin_end(12);

        // RCS business messages are often a picture with no text part; show the
        // picture, and only say "No text" when there is nothing else at all.
        for attachment in &message.attachments {
            if let Some(picture) = attachment_picture(attachment) {
                inner.append(&picture);
            } else {
                inner.append(&attachment_chip(attachment));
            }
        }
        if !message.body.trim().is_empty() || message.attachments.is_empty() {
            let body = gtk::Label::builder()
                .label(if message.body.trim().is_empty() {
                    gettext("No text")
                } else {
                    message.body.clone()
                })
                .xalign(0.0)
                .wrap(true)
                .selectable(true)
                .max_width_chars(60)
                .build();
            if message.body.trim().is_empty() {
                body.add_css_class("dim-label");
            }
            inner.append(&body);
        }
        let meta = gtk::Label::builder()
            .label(format!(
                "{} · {}",
                if incoming {
                    gettext("Received")
                } else {
                    gettext("Sent")
                },
                format_sms_date(message.date)
            ))
            .xalign(0.0)
            .build();
        meta.add_css_class("dim-label");
        meta.add_css_class("caption");
        inner.append(&meta);
        bubble.append(&inner);
        thread_box.append(&bubble);
    }

    let scroll = scroller.clone();
    glib::idle_add_local_once(move || {
        let adjustment = scroll.vadjustment();
        adjustment.set_value(adjustment.upper());
    });
}

/// Image attachments arrive as a small base64 JPEG; a texture loads straight
/// from those bytes, so no image crate is needed.
fn attachment_picture(attachment: &SmsAttachment) -> Option<gtk::Picture> {
    if !attachment.mime_type.starts_with("image/") {
        return None;
    }
    let bytes = crate::core::base64::decode(attachment.thumbnail.as_deref()?)?;
    let texture = gtk::gdk::Texture::from_bytes(&glib::Bytes::from_owned(bytes)).ok()?;
    let picture = gtk::Picture::for_paintable(&texture);
    picture.set_can_shrink(true);
    picture.set_content_fit(gtk::ContentFit::Contain);
    picture.set_size_request(240, 160);
    picture.set_halign(gtk::Align::Start);
    Some(picture)
}

/// Everything else (audio, video, documents) gets a chip with its name and
/// type instead of pretending there is something to open.
fn attachment_chip(attachment: &SmsAttachment) -> gtk::Box {
    let icon_name = if attachment.mime_type.starts_with("video/") {
        "video-x-generic-symbolic"
    } else if attachment.mime_type.starts_with("audio/") {
        "audio-x-generic-symbolic"
    } else {
        "mail-attachment-symbolic"
    };
    let name = if attachment.file_name.trim().is_empty() {
        if attachment.mime_type.starts_with("video/") {
            gettext("Video")
        } else if attachment.mime_type.starts_with("audio/") {
            gettext("Audio")
        } else {
            gettext("Attachment")
        }
    } else {
        attachment.file_name.clone()
    };

    let row = gtk::Box::new(gtk::Orientation::Horizontal, 6);
    let icon = gtk::Image::from_icon_name(icon_name);
    icon.add_css_class("dim-label");
    let label = gtk::Label::builder()
        .label(&name)
        .xalign(0.0)
        .ellipsize(gtk::pango::EllipsizeMode::Middle)
        .max_width_chars(40)
        .build();
    label.add_css_class("dim-label");
    label.add_css_class("caption");
    row.append(&icon);
    row.append(&label);
    row.set_tooltip_text(Some(&attachment.mime_type));
    row
}

fn refresh_clipboard(
    list: &gtk::ListBox,
    empty: &gtk::Label,
    history: &Rc<RefCell<ClipboardHistory>>,
    clear: &gtk::Button,
) {
    rebuild_clipboard(list, empty, history, clear);
}

fn rebuild_clipboard(
    list: &gtk::ListBox,
    empty: &gtk::Label,
    history: &Rc<RefCell<ClipboardHistory>>,
    clear: &gtk::Button,
) {
    while let Some(child) = list.first_child() {
        list.remove(&child);
    }

    let entries = history.borrow().entries().to_vec();
    empty.set_visible(entries.is_empty());
    list.set_visible(!entries.is_empty());
    clear.set_sensitive(!entries.is_empty());

    for (index, entry) in entries.into_iter().enumerate() {
        let title = entry.text.lines().next().unwrap_or_default().trim();
        let row = adw::ActionRow::builder()
            .title(title)
            .subtitle(format!(
                "{} · {}",
                clipboard_source_label(entry.source),
                clipboard_time(entry.time_ms)
            ))
            .title_lines(1)
            .build();

        let copy = gtk::Button::from_icon_name("edit-copy-symbolic");
        copy.add_css_class("flat");
        copy.set_tooltip_text(Some(&gettext("Copy this text again")));
        copy.update_property(&[gtk::accessible::Property::Label(&gettext("Copy"))]);
        copy.set_valign(gtk::Align::Center);
        row.add_suffix(&copy);

        let delete = gtk::Button::from_icon_name("user-trash-symbolic");
        delete.add_css_class("flat");
        delete.set_tooltip_text(Some(&gettext("Remove from history")));
        delete.update_property(&[gtk::accessible::Property::Label(&gettext(
            "Remove from history",
        ))]);
        delete.set_valign(gtk::Align::Center);
        row.add_suffix(&delete);

        let text = entry.text.clone();
        let history_for_copy = Rc::clone(history);
        let list_for_copy = list.clone();
        let empty_for_copy = empty.clone();
        let clear_for_copy = clear.clone();
        copy.connect_clicked(move |_| {
            list_for_copy.clipboard().set_text(&text);
            history_for_copy
                .borrow_mut()
                .add(&text, ClipboardSource::History);
            rebuild_clipboard(
                &list_for_copy,
                &empty_for_copy,
                &history_for_copy,
                &clear_for_copy,
            );
        });

        let history_for_delete = Rc::clone(history);
        let list_for_delete = list.clone();
        let empty_for_delete = empty.clone();
        let clear_for_delete = clear.clone();
        delete.connect_clicked(move |_| {
            history_for_delete.borrow_mut().remove(index);
            rebuild_clipboard(
                &list_for_delete,
                &empty_for_delete,
                &history_for_delete,
                &clear_for_delete,
            );
        });

        list.append(&row);
    }
}

fn clipboard_source_label(source: ClipboardSource) -> String {
    match source {
        ClipboardSource::Phone => gettext("From the phone"),
        ClipboardSource::Computer => gettext("Sent from this computer"),
        ClipboardSource::History => gettext("Copied from history"),
    }
}

fn clipboard_time(milliseconds: i64) -> String {
    glib::DateTime::from_unix_local(milliseconds / 1000)
        .ok()
        .and_then(|date| date.format("%b %e, %H:%M").ok())
        .map(|date| date.to_string())
        .unwrap_or_default()
}

/// The app icon the phone sent with the notification; a generic symbolic
/// icon when it did not (blocked images, an old packet, or no payload).
fn notification_icon(notification: &Notification) -> gtk::Widget {
    if let Some(bytes) = &notification.icon
        && let Ok(texture) = gtk::gdk::Texture::from_bytes(&glib::Bytes::from_owned(bytes.clone()))
    {
        let image = gtk::Image::from_paintable(Some(&texture));
        image.set_pixel_size(24);
        image.set_valign(gtk::Align::Start);
        image.set_size_request(24, 24);
        return image.upcast();
    }

    let image = gtk::Image::from_icon_name("application-x-executable-symbolic");
    image.set_pixel_size(24);
    image.set_valign(gtk::Align::Start);
    image.set_size_request(24, 24);
    image.add_css_class("dim-label");
    image.upcast()
}

fn sms_preview(message: &SmsMessage) -> String {
    if !message.body.trim().is_empty() {
        return message.body.replace('\n', " ");
    }
    // RCS business chats are often a picture with no text part.
    match message.attachments.first() {
        Some(attachment) if attachment.mime_type.starts_with("image/") => gettext("Photo"),
        Some(attachment) if attachment.mime_type.starts_with("video/") => gettext("Video"),
        Some(attachment) if attachment.mime_type.starts_with("audio/") => gettext("Audio"),
        Some(_) => gettext("Attachment"),
        None => gettext("No text"),
    }
}

fn format_sms_date(milliseconds: i64) -> String {
    glib::DateTime::from_unix_local(milliseconds / 1000)
        .ok()
        .and_then(|date| date.format("%b %e, %H:%M").ok())
        .map(|date| date.to_string())
        .unwrap_or_default()
}

/// The month heading between thread messages, e.g. "December 2026". The
/// format follows the system locale, exactly like the per-message timestamps.
fn format_sms_month(milliseconds: i64) -> String {
    glib::DateTime::from_unix_local(milliseconds / 1000)
        .ok()
        .and_then(|date| date.format("%B %Y").ok())
        .map(|date| date.to_string())
        .unwrap_or_default()
}

/// Rebuild the inbox and copy the new count into the shared live state so the
/// overview and the sidebar show it without waiting for the next adb poll.
#[allow(clippy::too_many_arguments)]
fn refresh_notifications(
    list: &gtk::ListBox,
    empty: &gtk::Label,
    notifications: &Rc<RefCell<Vec<Notification>>>,
    link: Option<&Rc<Link>>,
    widgets: &LiveWidgets,
    live: &Rc<RefCell<Option<LiveInfo>>>,
    info: &Rc<RefCell<Option<DeviceInfo>>>,
    plugins: &Rc<RefCell<Plugins>>,
) {
    {
        let mut slot = live.borrow_mut();
        let entry = slot.get_or_insert_with(LiveInfo::default);
        entry.notification_count = Some(notifications.borrow().len() as u32);
    }
    widgets.apply(
        live.borrow().as_ref(),
        info.borrow().as_ref(),
        &plugins.borrow(),
    );
    rebuild_notifications(
        list,
        empty,
        notifications,
        link,
        widgets,
        live,
        info,
        plugins,
    );
}

/// Replace every row. Each row's Dismiss/Reply button calls back into
/// `refresh_notifications` after it changes the list.
#[allow(clippy::too_many_arguments)]
fn rebuild_notifications(
    list: &gtk::ListBox,
    empty: &gtk::Label,
    notifications: &Rc<RefCell<Vec<Notification>>>,
    link: Option<&Rc<Link>>,
    widgets: &LiveWidgets,
    live: &Rc<RefCell<Option<LiveInfo>>>,
    info: &Rc<RefCell<Option<DeviceInfo>>>,
    plugins: &Rc<RefCell<Plugins>>,
) {
    while let Some(child) = list.first_child() {
        list.remove(&child);
    }
    let snapshot = notifications.borrow().clone();
    empty.set_visible(snapshot.is_empty());
    list.set_visible(!snapshot.is_empty());

    for notification in &snapshot {
        let row = gtk::ListBoxRow::new();
        row.set_activatable(false);
        // Every notification is its own card, not a row in one long list.
        row.add_css_class("card");
        row.set_margin_bottom(8);

        let outer = gtk::Box::new(gtk::Orientation::Horizontal, 12);
        outer.set_margin_top(8);
        outer.set_margin_bottom(8);
        outer.set_margin_start(12);
        outer.set_margin_end(12);
        // Revealed on hover (or keyboard focus), like the Reply button.
        let mut reveal: Vec<gtk::Button> = Vec::new();

        outer.append(&notification_icon(notification));

        let text = gtk::Box::new(gtk::Orientation::Vertical, 2);
        text.set_hexpand(true);

        let heading = notification.title.trim();
        let heading = if heading.is_empty() {
            notification.app_name.trim()
        } else {
            heading
        };
        let heading = if heading.is_empty() {
            gettext("Notification")
        } else {
            heading.to_owned()
        };
        let title = gtk::Label::builder()
            .label(&heading)
            .xalign(0.0)
            .ellipsize(gtk::pango::EllipsizeMode::End)
            .build();
        title.add_css_class("heading");
        text.append(&title);

        let body_text = if notification.text.trim().is_empty() {
            notification.app_name.clone()
        } else {
            notification.text.clone()
        };
        let mut expand: Option<gtk::Button> = None;
        if !body_text.trim().is_empty() {
            // Lines() alone does not cut text that carries its own newlines,
            // so the collapsed form is flattened and the full text is kept for
            // the expander.
            let full = body_text.trim().to_owned();
            let flat = full.split_whitespace().collect::<Vec<_>>().join(" ");
            let collapsible = flat.chars().count() > 160;
            let body = gtk::Label::builder()
                .label(if collapsible {
                    flat.as_str()
                } else {
                    full.as_str()
                })
                .xalign(0.0)
                .wrap(true)
                .lines(if collapsible { 3 } else { 0 })
                .ellipsize(gtk::pango::EllipsizeMode::End)
                .build();
            body.add_css_class("dim-label");
            text.append(&body);
            if collapsible {
                let toggle = gtk::Button::builder()
                    .icon_name("pan-down-symbolic")
                    .tooltip_text(gettext("Show the whole notification"))
                    .valign(gtk::Align::Center)
                    .build();
                toggle.add_css_class("flat");
                toggle.update_property(&[gtk::accessible::Property::Label(&gettext(
                    "Show the whole notification",
                ))]);
                reveal.push(toggle.clone());
                let expanded = Rc::new(Cell::new(false));
                toggle.connect_clicked({
                    let body = body.clone();
                    let toggle = toggle.clone();
                    let expanded = Rc::clone(&expanded);
                    let full = full.clone();
                    let flat = flat.clone();
                    move |_| {
                        if expanded.get() {
                            body.set_text(&flat);
                            body.set_lines(3);
                            toggle.set_icon_name("pan-down-symbolic");
                            toggle.set_tooltip_text(Some(&gettext("Show the whole notification")));
                            toggle.update_property(&[gtk::accessible::Property::Label(&gettext(
                                "Show the whole notification",
                            ))]);
                        } else {
                            body.set_text(&full);
                            body.set_lines(0);
                            toggle.set_icon_name("pan-up-symbolic");
                            toggle.set_tooltip_text(Some(&gettext("Show less")));
                            toggle.update_property(&[gtk::accessible::Property::Label(&gettext(
                                "Show less",
                            ))]);
                        }
                        expanded.set(!expanded.get());
                    }
                });
                expand = Some(toggle);
            }
        }
        outer.append(&text);

        if notification.request_reply_id.is_some() {
            let reply = gtk::Button::builder()
                .icon_name("mail-reply-sender-symbolic")
                .tooltip_text(gettext("Reply"))
                .valign(gtk::Align::Center)
                .build();
            reply.add_css_class("flat");
            reply.update_property(&[gtk::accessible::Property::Label(&gettext("Reply"))]);
            reply.set_sensitive(link.is_some());
            reveal.push(reply.clone());
            reply.connect_clicked({
                let link = link.cloned();
                let request_reply_id = notification.request_reply_id.clone().unwrap_or_default();
                let heading = heading.chars().take(80).collect::<String>();
                let list = list.clone();
                move |_| {
                    let parent = list
                        .root()
                        .and_then(|root| root.downcast::<gtk::Window>().ok());
                    show_reply_dialog(
                        parent.as_ref(),
                        link.clone(),
                        request_reply_id.clone(),
                        heading.clone(),
                    );
                }
            });
            outer.append(&reply);
        }

        let dismiss = gtk::Button::builder()
            .icon_name("window-close-symbolic")
            .tooltip_text(gettext("Dismiss on the phone"))
            .valign(gtk::Align::Center)
            .build();
        dismiss.add_css_class("flat");
        reveal.push(dismiss.clone());
        dismiss.set_sensitive(notification.clearable && link.is_some());
        if !notification.clearable {
            dismiss.set_tooltip_text(Some(&gettext("The phone keeps this notification")));
        }
        dismiss.connect_clicked({
            let link = link.cloned();
            let id = notification.id.clone();
            let notifications = Rc::clone(notifications);
            let list = list.clone();
            let empty = empty.clone();
            let widgets = widgets.clone();
            let live = Rc::clone(live);
            let info = Rc::clone(info);
            let plugins = Rc::clone(plugins);
            move |_| {
                if let Some(link) = &link {
                    link.dismiss_notification(&id);
                }
                notifications.borrow_mut().retain(|other| other.id != id);
                refresh_notifications(
                    &list,
                    &empty,
                    &notifications,
                    link.as_ref(),
                    &widgets,
                    &live,
                    &info,
                    &plugins,
                );
            }
        });
        // The arrow lives beside the dismiss button, not under the text.
        if let Some(toggle) = expand {
            outer.append(&toggle);
        }
        outer.append(&dismiss);

        reveal_on_hover(&outer, reveal);

        row.set_child(Some(&outer));
        list.append(&row);
    }
}

/// Keep the card quiet: these buttons only show while the pointer is on the
/// row or one of them has keyboard focus. Opacity, not visibility: a hidden
/// widget leaves the focus chain, and reserving the space stops the row from
/// jumping when the pointer arrives.
fn reveal_on_hover(container: &gtk::Box, buttons: Vec<gtk::Button>) {
    for button in &buttons {
        button.set_opacity(0.0);
        button.connect_notify_local(Some("has-focus"), move |button, _| {
            button.set_opacity(if button.has_focus() { 1.0 } else { 0.0 });
        });
    }

    let motion = gtk::EventControllerMotion::new();
    motion.connect_enter({
        let buttons = buttons.clone();
        move |_, _, _| {
            for button in &buttons {
                button.set_opacity(1.0);
            }
        }
    });
    motion.connect_leave({
        let buttons = buttons.clone();
        move |_| {
            for button in &buttons {
                if !button.has_focus() {
                    button.set_opacity(0.0);
                }
            }
        }
    });
    container.add_controller(motion);
}

fn show_reply_dialog(
    parent: Option<&gtk::Window>,
    link: Option<Rc<Link>>,
    request_reply_id: String,
    heading: String,
) {
    let entry = gtk::Entry::builder()
        .placeholder_text(gettext("Message"))
        .activates_default(true)
        .build();
    entry.update_property(&[gtk::accessible::Property::Label(&gettext("Reply message"))]);
    let dialog = adw::AlertDialog::builder()
        .heading(gettext("Reply"))
        .body(heading)
        .extra_child(&entry)
        .build();
    dialog.add_response("cancel", &gettext("Cancel"));
    dialog.add_response("send", &gettext("Send"));
    dialog.set_response_appearance("send", adw::ResponseAppearance::Suggested);
    dialog.set_default_response(Some("send"));
    dialog.set_close_response("cancel");
    dialog.connect_response(Some("send"), move |_, _| {
        let message = entry.text();
        if let Some(link) = &link {
            link.reply_notification(&request_reply_id, message.trim());
        }
    });
    dialog.present(parent);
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
        // The phone's own listening port is only known from its UDP
        // announcement. When it connected to Taoot first, Pair goes over that
        // open connection instead of dialing the phone.
        let subtitle = if peer.tcp_port != 0 {
            format!(
                "{} · {}",
                std::net::SocketAddr::new(peer.address, peer.tcp_port),
                gettext("Not paired")
            )
        } else {
            format!("{} · {}", peer.address, gettext("Not paired"))
        };
        let row = adw::ActionRow::builder()
            .title(peer.identity.device_name.as_str())
            .subtitle(subtitle)
            .build();
        row.add_prefix(&gtk::Image::from_icon_name("phone-symbolic"));

        let pair = gtk::Button::with_label(&gettext("Pair"));
        pair.add_css_class("suggested-action");
        pair.add_css_class("pill");
        pair.set_valign(gtk::Align::Center);
        pair.set_tooltip_text(Some(&if peer.tcp_port != 0 {
            gettext("Ask the phone to pair")
        } else {
            gettext("Pair over the connection the phone opened")
        }));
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

/// Two columns on a wide window, one column when narrow.
fn arrange_overview(grid: &gtk::Grid, cards: &[gtk::Box], narrow: bool) {
    for card in cards {
        card.unparent();
    }

    if narrow {
        for (row, card) in cards.iter().enumerate() {
            grid.attach(card, 0, row as i32, 1, 1);
        }
        return;
    }

    let spots = [(0, 0), (1, 0), (0, 1), (1, 1), (0, 2), (1, 2)];
    for (card, (column, row)) in cards.iter().zip(spots) {
        grid.attach(card, column, row, 1, 1);
    }
}

fn card(title: &str) -> (gtk::Box, gtk::Box) {
    let heading = gtk::Label::builder().label(title).xalign(0.0).build();
    heading.add_css_class("dim-label");
    heading.add_css_class("caption");

    let body = gtk::Box::new(gtk::Orientation::Vertical, 6);
    body.set_vexpand(true);
    let inner = gtk::Box::new(gtk::Orientation::Vertical, 6);
    inner.set_vexpand(true);
    inner.set_margin_top(12);
    inner.set_margin_bottom(12);
    inner.set_margin_start(14);
    inner.set_margin_end(14);
    inner.append(&heading);
    inner.append(&body);

    let card = gtk::Box::new(gtk::Orientation::Vertical, 0);
    card.add_css_class("card");
    card.set_hexpand(true);
    card.set_vexpand(true);
    card.set_size_request(200, -1);
    card.append(&inner);

    (card, body)
}

/// A small symbolic icon under a card title. The rule for Battery and
/// Notifications puts it on the value row, left of the number.
fn overview_icon(name: &str) -> gtk::Image {
    let icon = gtk::Image::from_icon_name(name);
    icon.set_pixel_size(18);
    icon.add_css_class("dim-label");
    // Without an explicit start alignment the image fills the card width and
    // GTK draws it in the middle.
    icon.set_halign(gtk::Align::Start);
    icon.set_valign(gtk::Align::Center);
    icon
}

/// Pushes a card footer to its bottom-left corner.
fn footer_spacer() -> gtk::Box {
    let spacer = gtk::Box::new(gtk::Orientation::Vertical, 0);
    spacer.set_vexpand(true);
    spacer
}

/// The card footer is the control; the card itself no longer behaves like a
/// button, so its text is not a hidden shortcut.
fn overview_button(text: &str, views: &gtk::Stack, page: &'static str) -> gtk::Button {
    let button = gtk::Button::with_label(text);
    button.add_css_class("pill");
    button.set_halign(gtk::Align::Start);
    button.set_margin_top(4);
    button.connect_clicked({
        let views = views.clone();
        move |_| views.set_visible_child_name(page)
    });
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

fn battery_state(status: Option<BatteryStatus>) -> String {
    match status {
        Some(BatteryStatus::Charging) => gettext("Charging"),
        Some(BatteryStatus::Discharging) => gettext("Discharging"),
        Some(BatteryStatus::NotCharging) => gettext("Not charging"),
        Some(BatteryStatus::Full) => gettext("Full"),
        _ => "—".to_owned(),
    }
}

fn wifi_text(on: Option<bool>, ssid: Option<&str>) -> String {
    match on {
        Some(false) => gettext("Off"),
        Some(true) => ssid.map(str::to_owned).unwrap_or_else(|| gettext("On")),
        None => "—".to_owned(),
    }
}

fn cell_text(sim: Option<&str>, network: Option<&str>) -> String {
    let mut parts: Vec<String> = Vec::new();
    if let Some(sim) = sim {
        parts.push(sim.to_owned());
    }
    if let Some(network) = network {
        parts.push(network.to_owned());
    }
    if parts.is_empty() {
        "—".to_owned()
    } else {
        parts.join(" · ")
    }
}
