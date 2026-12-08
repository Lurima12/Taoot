// SPDX-License-Identifier: GPL-3.0-or-later

//! Companion plugin packets (CR-19 stage C).
//!
//! Each KDE Connect plugin is a packet type. Tumbu advertises only the types
//! it really handles and only while the matching plugin switch is on, so
//! turning a switch off stops the phone from sending that data (M11 rule).
//!
//! Packet shapes are taken from the KDE Connect desktop plugins:
//! * `plugins/battery/batteryplugin.cpp` — `currentCharge`, `isCharging`,
//!   `thresholdEvent`;
//! * `plugins/connectivity-report/connectivity_reportplugin.cpp` —
//!   `signalStrengths` keyed by subscription, each with `networkType` and
//!   `signalStrength` 0-4;
//! * `plugins/ping/pingplugin.cpp` — an optional `message`;
//! * `plugins/notifications/notification.cpp` in KDE and
//!   `NotificationsPlugin.kt` on Android — `id`, `isCancel`, `appName`,
//!   `title`, `text`, `time`, `isClearable`, `requestReplyId`, `silent`.
//!   The phone requests that we ask for current notifications with
//!   `kdeconnect.notification.request` and a `request` flag, dismisses with
//!   `cancel`, and answers a reply with `kdeconnect.notification.reply`;
//! * `plugins/clipboard/clipboardplugin.cpp` — `kdeconnect.clipboard` with a
//!   `content` string;
//! * `plugins/telephony/telephonyplugin.h` and Android's `TelephonyPlugin.kt`
//!   — `kdeconnect.telephony` with `event` (`ringing`, `talking`,
//!   `missedCall`), `phoneNumber`, `contactName` and `isCancel`; the ringer
//!   is muted with `kdeconnect.telephony.request_mute`;
//! * `plugins/sms/smsplugin.h` and Android's `SMSPlugin.kt`/`SMSHelper.kt` —
//!   `kdeconnect.sms.messages` carries a `messages` array with `body`,
//!   `addresses`, `date`, `type`, `thread_id`, `sub_id`, `read`, an `event`
//!   bitmask and, for MMS/RCS, `attachments` (each with `part_id`,
//!   `mime_type`, an optional base64 `encoded_thumbnail` and a
//!   `unique_identifier`); Tumbu asks with
//!   `kdeconnect.sms.request_conversations` or
//!   `kdeconnect.sms.request_conversation` and sends with
//!   `kdeconnect.sms.request` (version 2, `addresses`, `messageBody`, `subID`).
//!   RCS business chats arrive as MMS whose address is an RBM agent such as
//!   `brand_xxxx_agent@rbm.goog`; those threads also list the user's own
//!   number, and the agent cannot be answered with a plain SMS.
//!
//! Core stays free of GTK imports.

use crate::core::kdeconnect::identity::Packet;
use crate::core::plugins::{Plugin, Plugins};

pub const PACKET_TYPE_BATTERY: &str = "kdeconnect.battery";
pub const PACKET_TYPE_CONNECTIVITY: &str = "kdeconnect.connectivity_report";
pub const PACKET_TYPE_PING: &str = "kdeconnect.ping";
/// Rings the phone. Android's FindMyPhone plugin listens for this; the Ping
/// plugin (`kdeconnect.ping`) only shows a notification on the computer.
pub const PACKET_TYPE_FINDMYPHONE_REQUEST: &str = "kdeconnect.findmyphone.request";
pub const PACKET_TYPE_NOTIFICATION: &str = "kdeconnect.notification";
pub const PACKET_TYPE_NOTIFICATION_REQUEST: &str = "kdeconnect.notification.request";
pub const PACKET_TYPE_NOTIFICATION_REPLY: &str = "kdeconnect.notification.reply";
pub const PACKET_TYPE_CLIPBOARD: &str = "kdeconnect.clipboard";
pub const PACKET_TYPE_TELEPHONY: &str = "kdeconnect.telephony";
pub const PACKET_TYPE_TELEPHONY_MUTE: &str = "kdeconnect.telephony.request_mute";
pub const PACKET_TYPE_SMS_MESSAGES: &str = "kdeconnect.sms.messages";
pub const PACKET_TYPE_SMS_REQUEST: &str = "kdeconnect.sms.request";
pub const PACKET_TYPE_SMS_REQUEST_CONVERSATIONS: &str = "kdeconnect.sms.request_conversations";
pub const PACKET_TYPE_SMS_REQUEST_CONVERSATION: &str = "kdeconnect.sms.request_conversation";
pub const PACKET_TYPE_RUNCOMMAND: &str = "kdeconnect.runcommand";
pub const PACKET_TYPE_RUNCOMMAND_OUTPUT: &str = "kdeconnect.runcommand.output";
/// What the phone sends; `kdeconnect_runcommand.json` declares it as the
/// plugin's supported (incoming) packet type while the desktop sends
/// `kdeconnect.runcommand` and `.output`.
pub const PACKET_TYPE_RUNCOMMAND_REQUEST: &str = "kdeconnect.runcommand.request";
/// Desktop -> phone file share. The packet carries `filename`, `payloadSize`
/// and `payloadTransferInfo` with the port the phone dials for the bytes.
pub const PACKET_TYPE_SHARE_REQUEST: &str = "kdeconnect.share.request";
/// Phone -> desktop input from KDE Connect's mousepad plugin.
pub const PACKET_TYPE_MOUSEPAD_REQUEST: &str = "kdeconnect.mousepad.request";
/// Desktop -> phone: whether this side can inject keyboard input.
pub const PACKET_TYPE_MOUSEPAD_KEYBOARDSTATE: &str = "kdeconnect.mousepad.keyboardstate";
/// Phone's presenter mode pointer motion.
pub const PACKET_TYPE_PRESENTER: &str = "kdeconnect.presenter";
/// Multimedia control: state to the phone and requests back.
pub const PACKET_TYPE_MPRIS: &str = "kdeconnect.mpris";
pub const PACKET_TYPE_MPRIS_REQUEST: &str = "kdeconnect.mpris.request";

/// KDE's SMS packet version; both sides send this one.
pub const SMS_PACKET_VERSION: i64 = 2;

/// The packet types Tumbu can accept and send for the enabled plugins. The
/// phone sends a plugin's packets only when the type is in our incoming
/// capabilities, and reads ours only from the outgoing list.
pub fn capabilities(plugins: &Plugins) -> (Vec<String>, Vec<String>) {
    let mut incoming = Vec::new();
    let mut outgoing = Vec::new();

    if plugins.is_enabled(Plugin::Battery) {
        incoming.push(PACKET_TYPE_BATTERY.to_owned());
    }
    if plugins.is_enabled(Plugin::Connectivity) {
        incoming.push(PACKET_TYPE_CONNECTIVITY.to_owned());
    }
    if plugins.is_enabled(Plugin::FindPhone) {
        // `ping` is the phone -> computer notification; `findmyphone.request`
        // is the computer -> phone ring.
        incoming.push(PACKET_TYPE_PING.to_owned());
        outgoing.push(PACKET_TYPE_PING.to_owned());
        outgoing.push(PACKET_TYPE_FINDMYPHONE_REQUEST.to_owned());
    }
    if plugins.is_enabled(Plugin::Notifications) {
        incoming.push(PACKET_TYPE_NOTIFICATION.to_owned());
        outgoing.push(PACKET_TYPE_NOTIFICATION_REQUEST.to_owned());
        outgoing.push(PACKET_TYPE_NOTIFICATION_REPLY.to_owned());
    }
    if plugins.is_enabled(Plugin::Clipboard) {
        incoming.push(PACKET_TYPE_CLIPBOARD.to_owned());
        outgoing.push(PACKET_TYPE_CLIPBOARD.to_owned());
    }
    if plugins.is_enabled(Plugin::Telephony) {
        incoming.push(PACKET_TYPE_TELEPHONY.to_owned());
        outgoing.push(PACKET_TYPE_TELEPHONY_MUTE.to_owned());
    }
    if plugins.is_enabled(Plugin::Messages) {
        incoming.push(PACKET_TYPE_SMS_MESSAGES.to_owned());
        outgoing.push(PACKET_TYPE_SMS_REQUEST.to_owned());
        outgoing.push(PACKET_TYPE_SMS_REQUEST_CONVERSATIONS.to_owned());
        outgoing.push(PACKET_TYPE_SMS_REQUEST_CONVERSATION.to_owned());
    }
    if plugins.is_enabled(Plugin::Share) {
        // One-way for now: Tumbu sends files. The phone's share plugin opens
        // the payload connection back to Tumbu when it has the bytes.
        outgoing.push(PACKET_TYPE_SHARE_REQUEST.to_owned());
    }
    if plugins.is_enabled(Plugin::RemoteInput) || plugins.is_enabled(Plugin::Presentation) {
        // Presentation sends its slide shortcuts as mousepad special keys,
        // so the capability follows either switch.
        incoming.push(PACKET_TYPE_MOUSEPAD_REQUEST.to_owned());
        outgoing.push(PACKET_TYPE_MOUSEPAD_KEYBOARDSTATE.to_owned());
    }
    if plugins.is_enabled(Plugin::Presentation) {
        incoming.push(PACKET_TYPE_PRESENTER.to_owned());
    }
    if plugins.is_enabled(Plugin::Multimedia) {
        incoming.push(PACKET_TYPE_MPRIS_REQUEST.to_owned());
        outgoing.push(PACKET_TYPE_MPRIS.to_owned());
    }
    if plugins.is_enabled(Plugin::Commands) {
        // KDE's run-command plugin: the phone sends `.request`, the host
        // answers with the command list and the output.
        incoming.push(PACKET_TYPE_RUNCOMMAND_REQUEST.to_owned());
        outgoing.push(PACKET_TYPE_RUNCOMMAND.to_owned());
        outgoing.push(PACKET_TYPE_RUNCOMMAND_OUTPUT.to_owned());
    }

    (incoming, outgoing)
}

/// A `kdeconnect.battery` packet. `currentCharge` is a percentage;
/// `isCharging` says whether the phone is on power.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct Battery {
    pub level: Option<u8>,
    pub charging: Option<bool>,
}

impl Battery {
    pub fn parse(packet: &Packet) -> Option<Self> {
        if packet.kind != PACKET_TYPE_BATTERY {
            return None;
        }
        let level = packet
            .body_i64("currentCharge")
            .and_then(|value| u8::try_from(value).ok())
            .filter(|level| *level <= 100);
        let charging = packet
            .body
            .get("isCharging")
            .and_then(|value| value.as_bool());

        // A packet with neither field tells us nothing.
        (level.is_some() || charging.is_some()).then_some(Self { level, charging })
    }
}

/// The best cellular subscription in a `kdeconnect.connectivity_report`.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct Connectivity {
    pub network_type: Option<String>,
    pub signal_level: Option<u8>,
}

impl Connectivity {
    /// KDE reports one entry per SIM and shows the strongest; Tumbu does the
    /// same so the sidebar matches the phone's own status bar.
    pub fn parse(packet: &Packet) -> Option<Self> {
        if packet.kind != PACKET_TYPE_CONNECTIVITY {
            return None;
        }
        let subscriptions = packet.body.get("signalStrengths")?.as_object()?;

        let mut best: Option<(u8, Connectivity)> = None;
        for subscription in subscriptions.values() {
            let network_type = subscription
                .get("networkType")
                .and_then(|value| value.as_str())
                .filter(|value| !value.is_empty())
                .map(str::to_owned);
            let level = subscription
                .get("signalStrength")
                .and_then(|value| value.as_i64())
                .and_then(|value| u8::try_from(value).ok())
                .filter(|level| *level <= 4);

            if network_type.is_none() && level.is_none() {
                continue;
            }

            let candidate = Connectivity {
                network_type,
                signal_level: level,
            };
            let stronger = best
                .as_ref()
                .is_none_or(|(best_level, _)| level.unwrap_or(0) > *best_level);
            if stronger {
                best = Some((level.unwrap_or(0), candidate));
            }
        }

        best.map(|(_, connectivity)| connectivity)
    }
}

/// One notification the phone currently shows.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct Notification {
    pub id: String,
    pub app_name: String,
    pub title: String,
    pub text: String,
    /// Milliseconds since the Unix epoch, when the phone posted it.
    pub time: Option<i64>,
    pub clearable: bool,
    pub silent: bool,
    /// Present when the phone accepts a text reply for this notification.
    pub request_reply_id: Option<String>,
    /// PNG bytes of the app icon, when the phone sent them (payload) or the
    /// link still has them cached by `payloadHash`.
    pub icon: Option<Vec<u8>>,
}

/// A notification packet either posts/updates one notification or removes it.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum NotificationUpdate {
    Posted(Notification),
    Cancelled { id: String },
}

impl NotificationUpdate {
    pub fn parse(packet: &Packet) -> Option<Self> {
        if packet.kind != PACKET_TYPE_NOTIFICATION {
            return None;
        }

        let id = packet.body_str("id")?.to_owned();
        if packet
            .body
            .get("isCancel")
            .and_then(|value| value.as_bool())
            .unwrap_or(false)
        {
            return Some(Self::Cancelled { id });
        }

        // Android sends `time` as a decimal string; accept a number too.
        let time = packet
            .body_i64("time")
            .or_else(|| packet.body_str("time")?.parse().ok());

        Some(Self::Posted(Notification {
            id,
            app_name: packet.body_str("appName").unwrap_or_default().to_owned(),
            title: packet.body_str("title").unwrap_or_default().to_owned(),
            text: packet.body_str("text").unwrap_or_default().to_owned(),
            time,
            clearable: packet
                .body
                .get("isClearable")
                .and_then(|value| value.as_bool())
                .unwrap_or(false),
            silent: packet
                .body
                .get("silent")
                .and_then(|value| value.as_bool())
                .unwrap_or(false),
            request_reply_id: packet
                .body_str("requestReplyId")
                .filter(|value| !value.is_empty())
                .map(str::to_owned),
            icon: None,
        }))
    }
}

/// A `kdeconnect.clipboard` packet carries the text to put on the clipboard.
pub fn clipboard_text(packet: &Packet) -> Option<String> {
    if packet.kind != PACKET_TYPE_CLIPBOARD {
        return None;
    }
    packet
        .body_str("content")
        .filter(|content| !content.is_empty())
        .map(str::to_owned)
}

/// The kind of telephony event the phone reports.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum CallEvent {
    Ringing,
    Talking,
    MissedCall,
}

/// One `kdeconnect.telephony` packet. A cancel says the previous ringing or
/// talking call ended.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Call {
    pub event: Option<CallEvent>,
    pub phone_number: Option<String>,
    pub contact_name: Option<String>,
    pub cancelled: bool,
}

impl Call {
    pub fn parse(packet: &Packet) -> Option<Self> {
        if packet.kind != PACKET_TYPE_TELEPHONY {
            return None;
        }

        // Android sends `isCancel` as the string "true" in older releases and
        // as a boolean in newer ones.
        let cancelled = match packet.body.get("isCancel") {
            Some(serde_json::Value::Bool(value)) => *value,
            Some(serde_json::Value::String(value)) => value == "true",
            _ => false,
        };
        let event = match packet.body_str("event") {
            Some("ringing") => Some(CallEvent::Ringing),
            Some("talking") => Some(CallEvent::Talking),
            Some("missedCall") => Some(CallEvent::MissedCall),
            _ => None,
        };

        if event.is_none() && !cancelled {
            return None;
        }

        Some(Self {
            event,
            phone_number: packet
                .body_str("phoneNumber")
                .filter(|value| !value.is_empty())
                .map(str::to_owned),
            contact_name: packet
                .body_str("contactName")
                .filter(|value| !value.is_empty())
                .map(str::to_owned),
            cancelled,
        })
    }

    /// The name to show: the contact if the phone knows it, else the number.
    pub fn caller(&self) -> Option<&str> {
        self.contact_name
            .as_deref()
            .or(self.phone_number.as_deref())
    }
}

/// One attachment on an MMS/RCS message. The phone only sends the scaled-down
/// thumbnail for images; other media carries its name and MIME type.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct SmsAttachment {
    pub part_id: i64,
    pub mime_type: String,
    /// The file name the phone reports, when it has one.
    pub file_name: String,
    /// Base64 JPEG for image parts (`encoded_thumbnail` in the packet).
    pub thumbnail: Option<String>,
}

/// One SMS/MMS message from `kdeconnect.sms.messages`.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct SmsMessage {
    pub thread_id: i64,
    pub body: String,
    /// Addresses taking part; the phone leaves the user's own out of SMS
    /// threads, but an RCS business thread also lists it.
    pub addresses: Vec<String>,
    /// Milliseconds since the Unix epoch.
    pub date: i64,
    /// Android's `Telephony.TextBasedSmsColumns.MESSAGE_TYPE_*`.
    pub kind: i64,
    pub read: bool,
    pub subscription_id: i64,
    /// Android's `Message.EVENT_*` bitmask; bit 1 marks a human-readable body.
    pub event: i64,
    pub attachments: Vec<SmsAttachment>,
}

impl SmsMessage {
    /// Android's `MESSAGE_TYPE_INBOX`.
    pub fn is_incoming(&self) -> bool {
        self.kind == 1
    }

    pub fn address(&self) -> Option<String> {
        (!self.addresses.is_empty()).then(|| self.addresses.join(", "))
    }

    /// RCS business chats use an email-like RBM agent as the peer address
    /// (`brand_xxxx_agent@rbm.goog`).
    pub fn business_agent(&self) -> Option<&str> {
        self.addresses
            .iter()
            .map(String::as_str)
            .find(|address| address.contains('@'))
    }

    /// The name to show for the other side. A business thread also lists the
    /// user's own number, so the agent is the peer.
    pub fn peer_label(&self) -> Option<String> {
        match self.business_agent() {
            Some(agent) => Some(business_name(agent)),
            None => self.address(),
        }
    }

    /// The single number a `kdeconnect.sms.request` can answer, if any.
    /// Business agents live on RCS, alphanumeric senders (brand names, short
    /// codes) cannot receive an SMS, and a group needs several targets, so all
    /// three return `None` instead of sending into a void.
    pub fn reply_number(&self) -> Option<&str> {
        if self.business_agent().is_some() {
            return None;
        }
        let mut numbers = self
            .addresses
            .iter()
            .map(String::as_str)
            .filter(|address| is_phone_number(address));
        let first = numbers.next()?;
        numbers.next().is_none().then_some(first)
    }

    pub fn is_business_chat(&self) -> bool {
        self.business_agent().is_some()
    }
}

/// Turn an RBM agent id into a readable name.
///
/// Android reports the peer as `<brand_slug>_<random>_agent@rbm.goog`, for
/// example `sample_bank_abc12345_agent@rbm.goog`. The domain, the `_agent`
/// suffix and the eight-character random token before it carry no meaning to
/// a person, so they are dropped and the slug becomes words. The result is
/// derived from the id alone; Tumbu does not guess a brand's real wordmark.
pub fn business_name(agent: &str) -> String {
    let slug = agent.split('@').next().unwrap_or(agent);
    let slug = slug.strip_suffix("_agent").unwrap_or(slug);
    let mut parts: Vec<&str> = slug.split('_').filter(|part| !part.is_empty()).collect();
    if parts.len() > 1 {
        let is_random = parts.last().is_some_and(|part| {
            part.len() == 8
                && part
                    .chars()
                    .all(|character| character.is_ascii_lowercase() || character.is_ascii_digit())
        });
        if is_random {
            parts.pop();
        }
    }

    let last = parts.len().saturating_sub(1);
    parts
        .iter()
        .enumerate()
        .map(|(index, part)| title_word(part, index == last))
        .collect::<Vec<_>>()
        .join(" ")
}

/// Capitalize a slug word, leaving connecting words such as "by" or "of" in
/// lowercase unless they end the name. Short slugs such as `abc` or `acme` are
/// acronyms, so they stay uppercase rather than becoming "Bni" and "Axa".
fn title_word(word: &str, last: bool) -> String {
    let small = matches!(word, "by" | "of" | "and" | "for" | "the" | "on" | "in");
    if !last && small {
        return (*word).to_owned();
    }
    let short_acronym =
        word.len() <= 3 && word.chars().all(|character| character.is_ascii_lowercase());
    if short_acronym {
        return word.to_uppercase();
    }
    let mut characters = word.chars();
    match characters.next() {
        Some(first) => first.to_uppercase().chain(characters).collect(),
        None => String::new(),
    }
}

/// A dialable address: digits with the usual separators. Short codes count;
/// anything with letters is a sender ID, not a reachable number.
pub fn is_phone_number(address: &str) -> bool {
    let digits = address.chars().filter(char::is_ascii_digit).count();
    digits >= 3
        && address.chars().all(|character| {
            character.is_ascii_digit() || matches!(character, '+' | '-' | ' ' | '(' | ')' | '.')
        })
}

fn json_number(value: &serde_json::Value) -> Option<i64> {
    value
        .as_i64()
        .or_else(|| value.as_str().and_then(|value| value.parse().ok()))
}

/// Every message in a `kdeconnect.sms.messages` batch.
pub fn sms_messages(packet: &Packet) -> Option<Vec<SmsMessage>> {
    if packet.kind != PACKET_TYPE_SMS_MESSAGES {
        return None;
    }
    let messages = packet.body.get("messages")?.as_array()?;

    Some(
        messages
            .iter()
            .filter_map(|message| {
                let body = message
                    .get("body")
                    .and_then(|value| value.as_str())
                    .unwrap_or_default()
                    .to_owned();
                let addresses = message
                    .get("addresses")
                    .and_then(|value| value.as_array())
                    .map(|addresses| {
                        addresses
                            .iter()
                            .filter_map(|address| {
                                address
                                    .get("address")
                                    .and_then(|value| value.as_str())
                                    .filter(|value| !value.is_empty())
                                    .map(str::to_owned)
                            })
                            .collect()
                    })
                    .unwrap_or_default();
                let attachments = message
                    .get("attachments")
                    .and_then(|value| value.as_array())
                    .map(|attachments| {
                        attachments
                            .iter()
                            .map(|attachment| SmsAttachment {
                                part_id: attachment
                                    .get("part_id")
                                    .and_then(json_number)
                                    .unwrap_or(-1),
                                mime_type: attachment
                                    .get("mime_type")
                                    .and_then(|value| value.as_str())
                                    .unwrap_or_default()
                                    .to_owned(),
                                file_name: attachment
                                    .get("unique_identifier")
                                    .and_then(|value| value.as_str())
                                    .unwrap_or_default()
                                    .to_owned(),
                                thumbnail: attachment
                                    .get("encoded_thumbnail")
                                    .and_then(|value| value.as_str())
                                    .map(str::to_owned),
                            })
                            .collect()
                    })
                    .unwrap_or_default();
                let thread_id = message.get("thread_id").and_then(json_number)?;

                Some(SmsMessage {
                    thread_id,
                    body,
                    addresses,
                    date: message.get("date").and_then(json_number).unwrap_or(0),
                    kind: message.get("type").and_then(json_number).unwrap_or(0),
                    read: message
                        .get("read")
                        .and_then(|value| {
                            value
                                .as_bool()
                                .or_else(|| json_number(value).map(|number| number != 0))
                        })
                        .unwrap_or(true),
                    subscription_id: message.get("sub_id").and_then(json_number).unwrap_or(-1),
                    event: message.get("event").and_then(json_number).unwrap_or(0),
                    attachments,
                })
            })
            .collect(),
    )
}

#[cfg(test)]
mod tests {
    use super::*;
    use serde_json::json;

    fn packet(kind: &str, body: serde_json::Value) -> Packet {
        Packet::new(kind, body)
    }

    #[test]
    fn battery_reads_charge_and_charging() {
        let battery = Battery::parse(&packet(
            PACKET_TYPE_BATTERY,
            json!({"currentCharge": 55, "isCharging": true, "thresholdEvent": 0}),
        ))
        .expect("battery");

        assert_eq!(battery.level, Some(55));
        assert_eq!(battery.charging, Some(true));
    }

    #[test]
    fn battery_rejects_other_packets_and_nonsense() {
        assert!(Battery::parse(&packet(PACKET_TYPE_PING, json!({}))).is_none());
        assert_eq!(
            Battery::parse(&packet(
                PACKET_TYPE_BATTERY,
                json!({"currentCharge": 120, "isCharging": false})
            ))
            .expect("battery")
            .level,
            None
        );
        assert!(
            Battery::parse(&packet(
                PACKET_TYPE_BATTERY,
                json!({"currentCharge": 40, "isCharging": false})
            ))
            .is_some()
        );
    }

    #[test]
    fn connectivity_picks_the_strongest_sim() {
        let connectivity = Connectivity::parse(&packet(
            PACKET_TYPE_CONNECTIVITY,
            json!({
                "signalStrengths": {
                    "0": {"networkType": "LTE", "signalStrength": 2},
                    "1": {"networkType": "5G", "signalStrength": 4}
                }
            }),
        ))
        .expect("connectivity");

        assert_eq!(connectivity.network_type.as_deref(), Some("5G"));
        assert_eq!(connectivity.signal_level, Some(4));
    }

    #[test]
    fn connectivity_handles_an_unknown_sim() {
        assert!(
            Connectivity::parse(&packet(
                PACKET_TYPE_CONNECTIVITY,
                json!({"signalStrengths": {}})
            ))
            .is_none()
        );
        assert!(
            Connectivity::parse(&packet(
                PACKET_TYPE_CONNECTIVITY,
                json!({"signalStrengths": {"0": {"signalStrength": 2}}})
            ))
            .is_some()
        );
    }

    #[test]
    fn capabilities_follow_the_plugin_switches() {
        let mut plugins = Plugins::default();
        let (incoming, outgoing) = capabilities(&plugins);
        assert!(incoming.contains(&PACKET_TYPE_BATTERY.to_owned()));
        assert!(incoming.contains(&PACKET_TYPE_CONNECTIVITY.to_owned()));
        assert!(incoming.contains(&PACKET_TYPE_NOTIFICATION.to_owned()));
        assert!(incoming.contains(&PACKET_TYPE_CLIPBOARD.to_owned()));
        assert!(incoming.contains(&PACKET_TYPE_TELEPHONY.to_owned()));
        assert!(incoming.contains(&PACKET_TYPE_SMS_MESSAGES.to_owned()));
        assert!(incoming.contains(&PACKET_TYPE_RUNCOMMAND_REQUEST.to_owned()));
        assert!(incoming.contains(&PACKET_TYPE_PRESENTER.to_owned()));
        assert!(incoming.contains(&PACKET_TYPE_MPRIS_REQUEST.to_owned()));
        assert!(outgoing.contains(&PACKET_TYPE_MPRIS.to_owned()));
        assert!(outgoing.contains(&PACKET_TYPE_PING.to_owned()));
        assert!(outgoing.contains(&PACKET_TYPE_FINDMYPHONE_REQUEST.to_owned()));
        assert!(outgoing.contains(&PACKET_TYPE_NOTIFICATION_REQUEST.to_owned()));
        assert!(outgoing.contains(&PACKET_TYPE_RUNCOMMAND.to_owned()));
        assert!(outgoing.contains(&PACKET_TYPE_RUNCOMMAND_OUTPUT.to_owned()));
        assert!(outgoing.contains(&PACKET_TYPE_SHARE_REQUEST.to_owned()));
        let mut remote = Plugins::default();
        remote.set_enabled(Plugin::RemoteInput, true);
        let (incoming, outgoing) = capabilities(&remote);
        assert!(incoming.contains(&PACKET_TYPE_MOUSEPAD_REQUEST.to_owned()));
        assert!(outgoing.contains(&PACKET_TYPE_MOUSEPAD_KEYBOARDSTATE.to_owned()));

        plugins.set_enabled(Plugin::Battery, false);
        plugins.set_enabled(Plugin::Connectivity, false);
        plugins.set_enabled(Plugin::FindPhone, false);
        plugins.set_enabled(Plugin::Notifications, false);
        plugins.set_enabled(Plugin::Clipboard, false);
        plugins.set_enabled(Plugin::Telephony, false);
        plugins.set_enabled(Plugin::Messages, false);
        plugins.set_enabled(Plugin::Commands, false);
        plugins.set_enabled(Plugin::Share, false);
        plugins.set_enabled(Plugin::RemoteInput, false);
        plugins.set_enabled(Plugin::Presentation, false);
        plugins.set_enabled(Plugin::Multimedia, false);
        let (incoming, outgoing) = capabilities(&plugins);
        assert!(incoming.is_empty());
        assert!(outgoing.is_empty());
    }

    #[test]
    fn notification_posts_with_a_reply_id() {
        let update = NotificationUpdate::parse(&packet(
            PACKET_TYPE_NOTIFICATION,
            json!({
                "id": "0|com.example|1|null|10",
                "appName": "Messages",
                "title": "Ada",
                "text": "See you at six",
                "time": "1764770000000",
                "isClearable": true,
                "silent": false,
                "requestReplyId": "reply-1"
            }),
        ))
        .expect("notification");

        let NotificationUpdate::Posted(notification) = update else {
            panic!("expected a posted notification");
        };
        assert_eq!(notification.app_name, "Messages");
        assert_eq!(notification.time, Some(1_764_770_000_000));
        assert!(notification.clearable);
        assert_eq!(notification.request_reply_id.as_deref(), Some("reply-1"));
    }

    #[test]
    fn notification_cancel_removes_by_id() {
        let update = NotificationUpdate::parse(&packet(
            PACKET_TYPE_NOTIFICATION,
            json!({"id": "abc", "isCancel": true}),
        ))
        .expect("cancel");

        assert_eq!(
            update,
            NotificationUpdate::Cancelled {
                id: "abc".to_owned()
            }
        );
    }

    #[test]
    fn clipboard_reads_text_and_ignores_other_packets() {
        assert_eq!(
            clipboard_text(&packet(PACKET_TYPE_CLIPBOARD, json!({"content": "hello"}))),
            Some("hello".to_owned())
        );
        assert!(clipboard_text(&packet(PACKET_TYPE_CLIPBOARD, json!({"content": ""}))).is_none());
        assert!(clipboard_text(&packet(PACKET_TYPE_PING, json!({"content": "x"}))).is_none());
    }

    #[test]
    fn telephony_reads_a_ringing_call() {
        let call = Call::parse(&packet(
            PACKET_TYPE_TELEPHONY,
            json!({"event": "ringing", "phoneNumber": "+15550100", "contactName": "Ada"}),
        ))
        .expect("call");
        assert_eq!(call.event, Some(CallEvent::Ringing));
        assert_eq!(call.caller(), Some("Ada"));
        assert!(!call.cancelled);
    }

    #[test]
    fn telephony_accepts_an_android_string_cancel() {
        let call = Call::parse(&packet(
            PACKET_TYPE_TELEPHONY,
            json!({"event": "ringing", "isCancel": "true"}),
        ))
        .expect("cancel");
        assert!(call.cancelled);
        assert!(Call::parse(&packet(PACKET_TYPE_TELEPHONY, json!({}))).is_none());
    }

    #[test]
    fn sms_reads_a_batch_of_messages() {
        let messages = sms_messages(&packet(
            PACKET_TYPE_SMS_MESSAGES,
            json!({
                "version": 2,
                "messages": [
                    {
                        "body": "See you at six",
                        "addresses": [{"address": "+15550100"}],
                        "date": 1764770000000_i64,
                        "type": 1,
                        "thread_id": 12,
                        "sub_id": 2,
                        "read": false
                    },
                    {
                        "body": "On my way",
                        "addresses": [],
                        "date": 1764770100000_i64,
                        "type": 2,
                        "thread_id": 12,
                        "read": true
                    }
                ]
            }),
        ))
        .expect("messages");

        assert_eq!(messages.len(), 2);
        assert_eq!(messages[0].address().as_deref(), Some("+15550100"));
        assert!(messages[0].is_incoming());
        assert!(!messages[0].read);
        assert_eq!(messages[0].subscription_id, 2);
        assert!(messages[1].address().is_none());
        assert!(!messages[1].is_incoming());
        assert!(sms_messages(&packet(PACKET_TYPE_PING, json!({}))).is_none());
    }

    #[test]
    fn sms_reads_an_rcs_business_message() {
        let messages = sms_messages(&packet(
            PACKET_TYPE_SMS_MESSAGES,
            json!({
                "version": 2,
                "messages": [{
                    "body": "",
                    "addresses": [
                        {"address": "abc_a1b2c3d4_agent@rbm.goog"},
                        {"address": "+15550100"}
                    ],
                    "date": 1765000000000_i64,
                    "type": 1,
                    "thread_id": 42,
                    "sub_id": 3,
                    "read": 1,
                    "event": 1,
                    "attachments": [{
                        "part_id": 7,
                        "mime_type": "image/jpeg",
                        "encoded_thumbnail": "aGVsbG8=",
                        "unique_identifier": "card.jpg"
                    }]
                }]
            }),
        ))
        .expect("messages");

        let message = &messages[0];
        assert!(message.is_business_chat());
        assert_eq!(
            message.business_agent(),
            Some("abc_a1b2c3d4_agent@rbm.goog")
        );
        assert_eq!(message.peer_label().as_deref(), Some("ABC"));
        assert_eq!(message.reply_number(), None);
        assert!(message.read);
        assert_eq!(message.event, 1);
        assert_eq!(message.attachments.len(), 1);
        assert_eq!(message.attachments[0].mime_type, "image/jpeg");
        assert_eq!(
            message.attachments[0].thumbnail.as_deref(),
            Some("aGVsbG8=")
        );
    }

    #[test]
    fn sms_reply_targets_only_a_single_number() {
        let mut message = SmsMessage {
            addresses: vec!["+15550100".to_owned()],
            ..SmsMessage::default()
        };
        assert_eq!(message.reply_number(), Some("+15550100"));

        message.addresses = vec!["+15550100".to_owned(), "+15550101".to_owned()];
        assert_eq!(message.reply_number(), None);

        message.addresses = vec!["Example Mobile".to_owned()];
        assert_eq!(message.reply_number(), None);
        assert_eq!(message.peer_label().as_deref(), Some("Example Mobile"));

        message.addresses = vec!["3636".to_owned()];
        assert_eq!(message.reply_number(), Some("3636"));
    }

    #[test]
    fn business_names_drop_the_random_token() {
        assert_eq!(
            business_name("sample_bank_abc12345_agent@rbm.goog"),
            "Sample Bank"
        );
        assert_eq!(
            business_name("sample_life_insurance_a1b2c3d4_agent@rbm.goog"),
            "Sample Life Insurance"
        );
        assert_eq!(
            business_name("sample_by_demo_digital_a1b2c3d4_agent@rbm.goog"),
            "Sample by Demo Digital"
        );
        assert_eq!(
            business_name("acme_financial_indonesia_a1b2c3d4_agent@rbm.goog"),
            "Acme Financial Indonesia"
        );
        assert_eq!(
            business_name("example_mobile_a1b2c3d4_agent@rbm.goog"),
            "Example Mobile"
        );
        assert_eq!(business_name("example@rbm.goog"), "Example");
        assert_eq!(business_name("plain"), "Plain");
    }

    #[test]
    fn phone_numbers_allow_the_usual_separators() {
        assert!(is_phone_number("+1 555-010-0100"));
        assert!(is_phone_number("(555) 010-0100"));
        assert!(!is_phone_number("Sample Bank"));
        assert!(!is_phone_number(""));
    }

    #[test]
    fn notification_needs_an_id() {
        assert!(
            NotificationUpdate::parse(&packet(PACKET_TYPE_NOTIFICATION, json!({"title": "x"})))
                .is_none()
        );
        assert!(NotificationUpdate::parse(&packet(PACKET_TYPE_PING, json!({}))).is_none());
    }
}
