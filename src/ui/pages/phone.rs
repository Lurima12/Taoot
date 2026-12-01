// SPDX-License-Identifier: GPL-3.0-or-later

//! Phone tab: the companion overview (CR-18).
//!
//! Battery, connection and notification count come from the shared live state
//! that the sidebar poller keeps fresh. Notifications list, messages,
//! clipboard, calls, commands and remote input need the KDE Connect companion
//! link (CR-19); until it exists those cards state that plainly instead of
//! offering buttons that do nothing.

use std::cell::RefCell;
use std::rc::Rc;

use adw::prelude::*;
use gettextrs::gettext;

use crate::core::adb::{Device, DeviceState};
use crate::core::device_info::{BatteryStatus, DeviceInfo};
use crate::core::live_info::LiveInfo;
use crate::core::plugins::{Plugin, Plugins};
use crate::ui::state::SharedState;

#[derive(Clone)]
pub struct PhonePage {
    root: gtk::Stack,
    current: Rc<RefCell<Option<Device>>>,
    live: Rc<RefCell<Option<LiveInfo>>>,
    info: Rc<RefCell<Option<DeviceInfo>>>,
    plugins: Rc<RefCell<Plugins>>,
    link_status: gtk::Label,
    battery_value: gtk::Label,
    battery_state: gtk::Label,
    battery_bar: gtk::ProgressBar,
    wifi_value: gtk::Label,
    cell_value: gtk::Label,
    notif_value: gtk::Label,
}

impl PhonePage {
    pub fn new(current: Rc<RefCell<Option<Device>>>, state: SharedState) -> Self {
        let SharedState {
            info,
            live,
            plugins,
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
        let notif_sub = gtk::Label::builder()
            .label(gettext(
                "Active notifications; the list needs the companion link.",
            ))
            .xalign(0.0)
            .wrap(true)
            .build();
        notif_sub.add_css_class("dim-label");
        notifications_body.append(&notif_value);
        notifications_body.append(&notif_sub);
        flow.insert(&notifications_card, -1);

        let (clipboard_card, clipboard_body) = card(&gettext("Clipboard"));
        clipboard_body.append(&status_label(&gettext("Needs the companion link (CR-19).")));
        flow.insert(&clipboard_card, -1);

        let (messages_card, messages_body) = card(&gettext("Messages"));
        messages_body.append(&status_label(&gettext("Needs the companion link (CR-19).")));
        flow.insert(&messages_card, -1);

        let (calls_card, calls_body) = card(&gettext("Calls"));
        calls_body.append(&status_label(&gettext("Needs the companion link (CR-19).")));
        flow.insert(&calls_card, -1);

        page.append(&flow);

        let clamp = adw::Clamp::new();
        clamp.set_maximum_size(980);
        clamp.set_child(Some(&page));

        let scrolled = gtk::ScrolledWindow::builder()
            .hscrollbar_policy(gtk::PolicyType::Never)
            .vexpand(true)
            .child(&clamp)
            .build();
        root.add_named(&scrolled, Some("content"));
        root.set_visible_child_name("placeholder");

        Self {
            root,
            current,
            live,
            info,
            plugins,
            link_status,
            battery_value,
            battery_state,
            battery_bar,
            wifi_value,
            cell_value,
            notif_value,
        }
    }

    pub fn widget(&self) -> &gtk::Stack {
        &self.root
    }

    /// Re-read the shared live state; called on selection and on every poll.
    pub fn refresh(&self) {
        let device = self.current.borrow().clone();
        let ready = device
            .as_ref()
            .is_some_and(|device| device.state == DeviceState::Ready);
        self.root
            .set_visible_child_name(if ready { "content" } else { "placeholder" });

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
        let off = gettext("Off");

        let level = live
            .as_ref()
            .and_then(|live| live.battery_level)
            .or_else(|| info.as_ref().and_then(|info| info.battery_level));
        let status = live
            .as_ref()
            .and_then(|live| live.battery_status)
            .or_else(|| info.as_ref().and_then(|info| info.battery_status));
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
            .as_ref()
            .and_then(|live| live.wifi_on)
            .or_else(|| info.as_ref().and_then(|info| info.wifi_on));
        let rssi = live
            .as_ref()
            .and_then(|live| live.wifi_rssi)
            .or_else(|| info.as_ref().and_then(|info| info.wifi_rssi));
        if plugins.is_enabled(Plugin::Connectivity) {
            self.wifi_value.set_label(&wifi_text(wifi_on, rssi));
        } else {
            self.wifi_value.set_label(&off);
        }

        let network = live
            .as_ref()
            .and_then(|live| live.network_type.clone())
            .or_else(|| info.as_ref().and_then(|info| info.network_type.clone()));
        let signal = live
            .as_ref()
            .and_then(|live| live.signal_level)
            .or_else(|| info.as_ref().and_then(|info| info.signal_level));
        if plugins.is_enabled(Plugin::Connectivity) {
            self.cell_value.set_label(&cell_text(network, signal));
        } else {
            self.cell_value.set_label(&off);
        }

        let count = live
            .as_ref()
            .and_then(|live| live.notification_count)
            .or_else(|| info.as_ref().and_then(|info| info.notification_count));
        if plugins.is_enabled(Plugin::Notifications) {
            self.notif_value.set_label(
                &count
                    .map(|count| count.to_string())
                    .unwrap_or_else(|| "—".to_owned()),
            );
        } else {
            self.notif_value.set_label(&off);
        }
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
