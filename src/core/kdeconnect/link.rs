// SPDX-License-Identifier: GPL-3.0-or-later

//! The companion link: discovery, TLS pairing and the connected phone.
//!
//! This is the manager the UI talks to. It owns Tumbu's identity and
//! certificate, announces the TCP port the phone should connect to, accepts
//! incoming links, starts outgoing pairing, and keeps pairing state in
//! [`TrustedDevices`]. Every fact about the wire protocol comes from the KDE
//! Connect desktop sources (`LanLinkProvider`, `PairingHandler`, `DeviceInfo`)
//! and was checked against the phone's KDE Connect app.
//!
//! Pairing is KDE's scheme, not a six-digit code:
//! * the requester sends `kdeconnect.pair` with `pair: true` and a timestamp;
//! * the other side shows a verification key and, when accepted, answers with
//!   `pair: true` (no timestamp);
//! * a rejection or unpair is `pair: false`.
//!
//! Core stays free of GTK imports; the UI owns the event receiver.

use std::collections::HashMap;
use std::net::{Ipv4Addr, SocketAddr, TcpListener, TcpStream};
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::mpsc::{self, Sender as CommandSender};
use std::sync::{Arc, Mutex};
use std::thread::{self, JoinHandle};
use std::time::{Duration, SystemTime, UNIX_EPOCH};

use async_channel::Sender;
use serde_json::json;

use crate::core::kdeconnect::cert::{self, Certificate};
use crate::core::kdeconnect::discovery::{Discovery, DiscoveryEvent};
use crate::core::kdeconnect::identity::{
    Identity, PROTOCOL_VERSION, Packet, Peer, TCP_PORT_MAX, TCP_PORT_MIN,
};
use crate::core::kdeconnect::plugins::{
    self, Battery, Call, Connectivity, NotificationUpdate, SmsMessage,
};
use crate::core::kdeconnect::store::LinkSettings;
use crate::core::kdeconnect::transport::{self, Connection, Received};
use crate::core::kdeconnect::trust::{TrustedDevice, TrustedDevices};
use crate::core::plugins::Plugins;

pub const PACKET_TYPE_PAIR: &str = "kdeconnect.pair";

/// KDE rejects pairing requests whose clocks differ by more than 30 minutes.
const PAIRING_TIMESTAMP_SLACK: i64 = 1800;
/// How long to wait for the phone to answer a pairing request.
const PAIRING_TIMEOUT: Duration = Duration::from_secs(60);
/// How long the user has to accept a request that came from the phone.
const INCOMING_DECISION_TIMEOUT: Duration = Duration::from_secs(120);
/// Read timeout on a connected link, so stop flags and commands are serviced.
const LINK_READ_TIMEOUT: Duration = Duration::from_secs(1);

#[derive(Clone, Debug, PartialEq, Eq)]
pub enum LinkEvent {
    /// A device announced itself on the network.
    Peer(Peer),
    /// Tumbu asked the phone to pair and is waiting for the answer.
    Pairing {
        device_name: String,
    },
    /// The phone asks whether Tumbu may pair with it.
    PairRequest {
        device_id: String,
        device_name: String,
        fingerprint: String,
        verification_key: String,
    },
    /// Both sides accepted; the certificate is now pinned.
    Paired {
        device: TrustedDevice,
    },
    /// The encrypted link to a paired phone is up.
    Connected {
        device_id: String,
    },
    PairFailed {
        message: String,
    },
    Unpaired {
        device_id: String,
    },
    /// An established link ended.
    Disconnected {
        device_id: String,
    },
    /// The phone sent its battery state.
    Battery {
        device_id: String,
        battery: Battery,
    },
    /// The phone sent its cellular connectivity.
    Connectivity {
        device_id: String,
        connectivity: Connectivity,
    },
    /// The phone asked us to ring.
    Ping {
        device_id: String,
        message: Option<String>,
    },
    /// The phone posted, updated or removed one of its notifications.
    Notification {
        device_id: String,
        update: NotificationUpdate,
    },
    /// The phone put text on its clipboard.
    Clipboard {
        device_id: String,
        content: String,
    },
    /// The phone reports a call event or that the last one ended.
    Call {
        device_id: String,
        call: Call,
    },
    /// A batch of SMS/MMS messages.
    Sms {
        device_id: String,
        messages: Vec<SmsMessage>,
    },
    /// Discovery or the TCP listener cannot run.
    Unavailable(String),
}

struct Pending {
    decision: mpsc::Sender<bool>,
}

struct Shared {
    identity: Identity,
    /// Packet types advertised in the identity, rebuilt when a plugin switch
    /// changes. The base identity stays immutable.
    capabilities: Mutex<(Vec<String>, Vec<String>)>,
    plugins: Mutex<Plugins>,
    certificate: Certificate,
    trust: Mutex<TrustedDevices>,
    events: Sender<LinkEvent>,
    pending: Mutex<HashMap<String, Pending>>,
    /// Packet senders for established links, used to unpair politely.
    links: Mutex<HashMap<String, CommandSender<Packet>>>,
}

impl Shared {
    fn emit(&self, event: LinkEvent) {
        let _ = self.events.send_blocking(event);
    }

    /// The identity to put on the wire, with the current capabilities.
    fn identity(&self) -> Identity {
        let mut identity = self.identity.clone();
        if let Ok(capabilities) = self.capabilities.lock() {
            identity.incoming_capabilities = capabilities.0.clone();
            identity.outgoing_capabilities = capabilities.1.clone();
        }
        identity
    }

    fn plugin_enabled(&self, plugin: crate::core::plugins::Plugin) -> bool {
        self.plugins
            .lock()
            .map(|plugins| plugins.is_enabled(plugin))
            .unwrap_or(false)
    }

    fn trusted(&self, device_id: &str) -> Option<TrustedDevice> {
        self.trust
            .lock()
            .ok()
            .and_then(|trust| trust.get(device_id).cloned())
    }
}

/// A running link manager. Dropping it stops discovery and the TCP listener.
pub struct Link {
    shared: Arc<Shared>,
    stop: Arc<AtomicBool>,
    discovery: Option<Discovery>,
    discovery_forwarder: Option<JoinHandle<()>>,
    accept_thread: Option<JoinHandle<()>>,
}

impl Link {
    /// Bind the TCP port, load the identity and certificate, and start
    /// announcing on the network. Errors are also sent as
    /// [`LinkEvent::Unavailable`] when the UI is already listening.
    pub fn start(events: Sender<LinkEvent>, plugins: Plugins) -> Result<Self, String> {
        let settings = LinkSettings::load();
        let capabilities = plugins::capabilities(&plugins);
        let mut identity = settings.identity();
        identity.incoming_capabilities = capabilities.0.clone();
        identity.outgoing_capabilities = capabilities.1.clone();
        let certificate = Certificate::load_or_create(&settings.device_id)?;
        let (listener, port) = bind_listener()?;

        let shared = Arc::new(Shared {
            identity,
            capabilities: Mutex::new(capabilities),
            plugins: Mutex::new(plugins),
            certificate,
            trust: Mutex::new(TrustedDevices::load()),
            events,
            pending: Mutex::new(HashMap::new()),
            links: Mutex::new(HashMap::new()),
        });

        let stop = Arc::new(AtomicBool::new(false));
        let accept_thread = start_accepting(Arc::clone(&shared), listener, Arc::clone(&stop));

        let (discovery_sender, discovery_receiver) = async_channel::unbounded();
        let discovery = Discovery::start(shared.identity(), port, discovery_sender);
        let discovery_forwarder = {
            let shared = Arc::clone(&shared);
            thread::spawn(move || {
                while let Ok(event) = discovery_receiver.recv_blocking() {
                    match event {
                        DiscoveryEvent::Peer(peer) => {
                            shared.emit(LinkEvent::Peer(peer.clone()));
                            if shared.trusted(&peer.identity.device_id).is_some()
                                && !is_connected(&shared, &peer.identity.device_id)
                            {
                                let shared = Arc::clone(&shared);
                                thread::spawn(move || connect_trusted(&shared, peer));
                            }
                        }
                        DiscoveryEvent::Unavailable(error) => {
                            shared.emit(LinkEvent::Unavailable(error))
                        }
                    }
                }
            })
        };

        Ok(Self {
            shared,
            stop,
            discovery: Some(discovery),
            discovery_forwarder: Some(discovery_forwarder),
            accept_thread: Some(accept_thread),
        })
    }

    /// Announce right away instead of waiting for the next interval.
    pub fn scan_now(&self) {
        if let Some(discovery) = &self.discovery {
            discovery.scan_now();
        }
    }

    /// Follow the plugin switches: advertise only the packet types Tumbu
    /// really handles, and stop handling the others immediately.
    pub fn set_plugins(&self, plugins: Plugins) {
        let unchanged = self
            .shared
            .plugins
            .lock()
            .map(|current| *current == plugins)
            .unwrap_or(false);
        if unchanged {
            return;
        }

        let capabilities = plugins::capabilities(&plugins);
        if let Ok(mut current) = self.shared.capabilities.lock() {
            *current = capabilities;
        }
        if let Ok(mut current) = self.shared.plugins.lock() {
            *current = plugins;
        }
        if let Some(discovery) = &self.discovery {
            discovery.set_identity(self.shared.identity());
        }
    }

    /// Ring every connected phone. KDE's Find my phone plugin reacts to a
    /// `kdeconnect.ping` packet.
    pub fn ping(&self) {
        self.broadcast(Packet::new(plugins::PACKET_TYPE_PING, json!({})));
    }

    /// Ask a phone for the notifications it currently shows. Sent right after
    /// a link comes up and from the refresh button.
    pub fn request_notifications(&self) {
        self.broadcast(Packet::new(
            plugins::PACKET_TYPE_NOTIFICATION_REQUEST,
            json!({"request": true}),
        ));
    }

    /// Dismiss a notification on the phone. KDE sends the id in a
    /// `kdeconnect.notification.request` packet.
    pub fn dismiss_notification(&self, id: &str) {
        self.broadcast(Packet::new(
            plugins::PACKET_TYPE_NOTIFICATION_REQUEST,
            json!({"cancel": id}),
        ));
    }

    /// Answer a repliable notification. KDE sends
    /// `kdeconnect.notification.reply` with the request id and the text.
    pub fn reply_notification(&self, request_reply_id: &str, message: &str) {
        self.broadcast(Packet::new(
            plugins::PACKET_TYPE_NOTIFICATION_REPLY,
            json!({"requestReplyId": request_reply_id, "message": message}),
        ));
    }

    /// Put text on the phone's clipboard.
    pub fn send_clipboard(&self, content: &str) {
        self.broadcast(Packet::new(
            plugins::PACKET_TYPE_CLIPBOARD,
            json!({"content": content}),
        ));
    }

    /// Mute the phone's ringer while a call is coming in.
    pub fn mute_ringer(&self) {
        self.broadcast(Packet::new(
            plugins::PACKET_TYPE_TELEPHONY_MUTE,
            json!({"action": "mute"}),
        ));
    }

    /// Ask for the newest message in every SMS thread.
    pub fn request_conversations(&self) {
        self.broadcast(Packet::new(
            plugins::PACKET_TYPE_SMS_REQUEST_CONVERSATIONS,
            json!({}),
        ));
    }

    /// Ask for the messages in one thread, newest first.
    pub fn request_conversation(&self, thread_id: i64) {
        self.broadcast(Packet::new(
            plugins::PACKET_TYPE_SMS_REQUEST_CONVERSATION,
            json!({
                "threadID": thread_id,
                "rangeStartTimestamp": -1,
                "numberToRequest": 200
            }),
        ));
    }

    /// Send a text message to one number. `subscription_id` picks the SIM;
    /// pass -1 to let the phone use its default.
    pub fn send_sms(&self, address: &str, body: &str, subscription_id: i64) {
        let mut packet = json!({
            "version": plugins::SMS_PACKET_VERSION,
            "addresses": [{"address": address}],
            "messageBody": body
        });
        if subscription_id >= 0 {
            packet["subID"] = json!(subscription_id);
        }
        self.broadcast(Packet::new(plugins::PACKET_TYPE_SMS_REQUEST, packet));
    }

    fn broadcast(&self, packet: Packet) {
        if let Ok(links) = self.shared.links.lock() {
            for link in links.values() {
                let _ = link.send(packet.clone());
            }
        }
    }

    pub fn trusted(&self) -> Vec<TrustedDevice> {
        self.shared
            .trust
            .lock()
            .map(|trust| trust.all().to_vec())
            .unwrap_or_default()
    }

    /// Ask the phone to pair. Runs on its own thread so the UI stays live.
    pub fn pair(&self, peer: Peer) {
        let shared = Arc::clone(&self.shared);
        thread::spawn(move || pair_with(&shared, peer));
    }

    pub fn accept(&self, device_id: &str) {
        self.decide(device_id, true);
    }

    pub fn reject(&self, device_id: &str) {
        self.decide(device_id, false);
    }

    fn decide(&self, device_id: &str, accept: bool) {
        let decision = self
            .shared
            .pending
            .lock()
            .ok()
            .and_then(|mut pending| pending.remove(device_id));
        if let Some(pending) = decision {
            let _ = pending.decision.send(accept);
        }
    }

    /// Forget a paired device and tell the phone when a link is open.
    pub fn unpair(&self, device_id: &str) {
        let removed = self
            .shared
            .trust
            .lock()
            .map(|mut trust| {
                let removed = trust.remove(device_id);
                if removed {
                    trust.save();
                }
                removed
            })
            .unwrap_or(false);

        if removed {
            if let Ok(links) = self.shared.links.lock()
                && let Some(link) = links.get(device_id)
            {
                let _ = link.send(Packet::new(PACKET_TYPE_PAIR, json!({"pair": false})));
            }
            self.shared.emit(LinkEvent::Unpaired {
                device_id: device_id.to_owned(),
            });
        }
    }
}

impl Drop for Link {
    fn drop(&mut self) {
        self.stop.store(true, Ordering::Relaxed);
        self.discovery.take();
        if let Some(thread) = self.discovery_forwarder.take() {
            let _ = thread.join();
        }
        if let Some(thread) = self.accept_thread.take() {
            let _ = thread.join();
        }
    }
}

fn start_accepting(
    shared: Arc<Shared>,
    listener: TcpListener,
    stop: Arc<AtomicBool>,
) -> JoinHandle<()> {
    thread::spawn(move || {
        let _ = listener.set_nonblocking(true);
        while !stop.load(Ordering::Relaxed) {
            match listener.accept() {
                Ok((tcp, _)) => {
                    let shared = Arc::clone(&shared);
                    thread::spawn(move || incoming(&shared, tcp));
                }
                Err(error) if error.kind() == std::io::ErrorKind::WouldBlock => {
                    thread::sleep(Duration::from_millis(100));
                }
                Err(_) => thread::sleep(Duration::from_millis(200)),
            }
        }
    })
}

fn pair_with(shared: &Arc<Shared>, peer: Peer) {
    let address = SocketAddr::new(peer.address, peer.tcp_port);
    let target_id = peer.identity.device_id.clone();
    let identity = shared.identity();

    let mut connection = match transport::connect_as_initiator(
        address,
        &identity,
        &target_id,
        PROTOCOL_VERSION,
        &shared.certificate,
        expected_certificate(shared, &target_id).as_ref(),
    ) {
        Ok(connection) => connection,
        Err(error) => {
            shared.emit(LinkEvent::PairFailed {
                message: format!("Could not reach the phone: {error}"),
            });
            return;
        }
    };

    shared.emit(LinkEvent::Pairing {
        device_name: peer.identity.device_name.clone(),
    });

    let timestamp = unix_now();
    let request = Packet::new(
        PACKET_TYPE_PAIR,
        json!({"pair": true, "timestamp": timestamp}),
    );
    if let Err(error) = connection.send(&request) {
        shared.emit(LinkEvent::PairFailed { message: error });
        return;
    }

    let deadline = SystemTime::now() + PAIRING_TIMEOUT;
    loop {
        if SystemTime::now() > deadline {
            let _ = connection.send(&Packet::new(PACKET_TYPE_PAIR, json!({"pair": false})));
            shared.emit(LinkEvent::PairFailed {
                message: "The phone did not answer the pairing request.".to_owned(),
            });
            return;
        }

        match connection.receive() {
            Ok(Received::Packet(packet)) if packet.kind == PACKET_TYPE_PAIR => {
                let wants_pair = packet
                    .body
                    .get("pair")
                    .and_then(serde_json::Value::as_bool)
                    .unwrap_or(false);
                if wants_pair {
                    if finish_pairing(shared, &connection, peer.identity.device_name.clone()) {
                        shared.emit(LinkEvent::Connected {
                            device_id: target_id.clone(),
                        });
                        monitor(shared, connection, target_id);
                    }
                } else {
                    shared.emit(LinkEvent::PairFailed {
                        message: "The phone rejected the pairing request.".to_owned(),
                    });
                }
                return;
            }
            Ok(Received::Packet(_)) | Ok(Received::Timeout) => continue,
            Ok(Received::Closed) => {
                shared.emit(LinkEvent::PairFailed {
                    message: "The phone closed the connection before pairing finished.".to_owned(),
                });
                return;
            }
            Err(error) => {
                shared.emit(LinkEvent::PairFailed { message: error });
                return;
            }
        }
    }
}

fn incoming(shared: &Arc<Shared>, tcp: TcpStream) {
    let remote = tcp.peer_addr().ok().map(|address| address.ip());
    let lookup = {
        let shared = Arc::clone(shared);
        move |device_id: &str| {
            shared
                .trust
                .lock()
                .ok()
                .and_then(|trust| trust.certificate(device_id))
        }
    };

    let identity = shared.identity();
    let mut connection =
        match transport::accept_as_responder(tcp, &identity, &shared.certificate, lookup) {
            Ok(connection) => connection,
            Err(_) => return,
        };

    let device_id = connection.peer().device_id.clone();
    let device_name = connection.peer().device_name.clone();

    if shared.trusted(&device_id).is_none()
        && let Some(address) = remote
    {
        // Android answers our announcement by opening this TCP connection
        // instead of sending its own identity back over UDP (see
        // `LanLinkProvider.udpPacketReceived`), so the phone is known here
        // first. Its KDE Connect app listens on a port from the UDP identity
        // packet, which Tumbu has not seen yet: tcp_port 0 means "pair from
        // the phone".
        shared.emit(LinkEvent::Peer(Peer {
            identity: connection.peer().clone(),
            address,
            tcp_port: 0,
        }));
    }

    if let Some(device) = shared.trusted(&device_id) {
        shared.emit(LinkEvent::Paired {
            device: device.clone(),
        });
        shared.emit(LinkEvent::Connected {
            device_id: device.id.clone(),
        });
        monitor(shared, connection, device.id);
        return;
    }

    let deadline = SystemTime::now() + PAIRING_TIMEOUT;
    loop {
        if SystemTime::now() > deadline {
            return;
        }

        match connection.receive() {
            Ok(Received::Packet(packet)) if packet.kind == PACKET_TYPE_PAIR => {
                let wants_pair = packet
                    .body
                    .get("pair")
                    .and_then(serde_json::Value::as_bool)
                    .unwrap_or(false);
                if !wants_pair {
                    let _ = connection.send(&Packet::new(PACKET_TYPE_PAIR, json!({"pair": false})));
                    return;
                }

                let Some(timestamp) = packet.body_i64("timestamp") else {
                    return;
                };
                if !timestamp_is_plausible(timestamp, unix_now()) {
                    let _ = connection.send(&Packet::new(PACKET_TYPE_PAIR, json!({"pair": false})));
                    shared.emit(LinkEvent::PairFailed {
                        message: "The phone's clock is out of sync; pairing was refused."
                            .to_owned(),
                    });
                    return;
                }

                let (decision_sender, decision_receiver) = mpsc::channel();
                if let Ok(mut pending) = shared.pending.lock() {
                    pending.insert(
                        device_id.clone(),
                        Pending {
                            decision: decision_sender,
                        },
                    );
                }

                let key = cert::verification_key(
                    shared.certificate.x509(),
                    connection.peer_certificate(),
                    timestamp,
                );
                shared.emit(LinkEvent::PairRequest {
                    device_id: device_id.clone(),
                    device_name: device_name.clone(),
                    fingerprint: cert::fingerprint(connection.peer_certificate()),
                    verification_key: key,
                });

                match decision_receiver.recv_timeout(INCOMING_DECISION_TIMEOUT) {
                    Ok(true) => {
                        if connection
                            .send(&Packet::new(PACKET_TYPE_PAIR, json!({"pair": true})))
                            .is_err()
                        {
                            return;
                        }
                        if finish_pairing(shared, &connection, device_name.clone()) {
                            shared.emit(LinkEvent::Connected {
                                device_id: device_id.clone(),
                            });
                            monitor(shared, connection, device_id);
                        }
                    }
                    Ok(false) => {
                        let _ =
                            connection.send(&Packet::new(PACKET_TYPE_PAIR, json!({"pair": false})));
                    }
                    Err(_) => {
                        if let Ok(mut pending) = shared.pending.lock() {
                            pending.remove(&device_id);
                        }
                        let _ =
                            connection.send(&Packet::new(PACKET_TYPE_PAIR, json!({"pair": false})));
                    }
                }
                return;
            }
            Ok(Received::Packet(_)) | Ok(Received::Timeout) => continue,
            Ok(Received::Closed) => return,
            Err(_) => return,
        }
    }
}

/// Store the peer certificate, announce the pairing and keep a packet sender
/// for a later unpair. Both sides call this after accepting.
fn finish_pairing(shared: &Arc<Shared>, connection: &Connection, name: String) -> bool {
    let peer = connection.peer();
    let Ok(pem) = connection
        .peer_certificate()
        .to_pem()
        .map(|pem| String::from_utf8_lossy(&pem).into_owned())
    else {
        shared.emit(LinkEvent::PairFailed {
            message: "The phone's certificate could not be read.".to_owned(),
        });
        return false;
    };

    let device = TrustedDevice {
        id: peer.device_id.clone(),
        name,
        certificate: pem,
        protocol_version: peer.protocol_version,
    };

    if let Ok(mut trust) = shared.trust.lock() {
        trust.insert(device.clone());
        trust.save();
    }

    shared.emit(LinkEvent::Paired {
        device: device.clone(),
    });
    true
}

/// Keep an established link open and watch for the phone closing or unpairing.
fn monitor(shared: &Arc<Shared>, mut connection: Connection, device_id: String) {
    let (sender, receiver) = mpsc::channel();
    if let Ok(mut links) = shared.links.lock() {
        links.insert(device_id.clone(), sender);
    }

    connection.set_read_timeout(LINK_READ_TIMEOUT);

    if shared.plugin_enabled(crate::core::plugins::Plugin::Notifications) {
        // The phone pushes new notifications but only sends the ones that
        // were already showing when we ask for them.
        let _ = connection.send(&Packet::new(
            plugins::PACKET_TYPE_NOTIFICATION_REQUEST,
            json!({"request": true}),
        ));
    }
    if shared.plugin_enabled(crate::core::plugins::Plugin::Messages) {
        // One packet per conversation with its newest message.
        let _ = connection.send(&Packet::new(
            plugins::PACKET_TYPE_SMS_REQUEST_CONVERSATIONS,
            json!({}),
        ));
    }

    loop {
        while let Ok(packet) = receiver.try_recv() {
            if connection.send(&packet).is_err() {
                break;
            }
        }

        match connection.receive() {
            Ok(Received::Packet(packet)) if packet.kind == PACKET_TYPE_PAIR => {
                let wants_pair = packet
                    .body
                    .get("pair")
                    .and_then(serde_json::Value::as_bool)
                    .unwrap_or(false);
                if !wants_pair {
                    if let Ok(mut trust) = shared.trust.lock() {
                        trust.remove(&device_id);
                        trust.save();
                    }
                    shared.emit(LinkEvent::Unpaired {
                        device_id: device_id.clone(),
                    });
                    break;
                }
            }
            Ok(Received::Packet(packet)) => dispatch(shared, &device_id, packet),
            Ok(Received::Timeout) => {}
            Ok(Received::Closed) | Err(_) => {
                shared.emit(LinkEvent::Disconnected {
                    device_id: device_id.clone(),
                });
                break;
            }
        }
    }

    if let Ok(mut links) = shared.links.lock() {
        links.remove(&device_id);
    }
}

fn expected_certificate(shared: &Arc<Shared>, device_id: &str) -> Option<openssl::x509::X509> {
    shared
        .trusted(device_id)
        .and_then(|device| device.certificate())
}

fn is_connected(shared: &Arc<Shared>, device_id: &str) -> bool {
    shared
        .links
        .lock()
        .map(|links| links.contains_key(device_id))
        .unwrap_or(false)
}

/// Reconnect to a phone that is already paired, without asking again.
fn connect_trusted(shared: &Arc<Shared>, peer: Peer) {
    let device_id = peer.identity.device_id.clone();
    let Some(expected) = expected_certificate(shared, &device_id) else {
        return;
    };

    let address = SocketAddr::new(peer.address, peer.tcp_port);
    let identity = shared.identity();
    let connection = match transport::connect_as_initiator(
        address,
        &identity,
        &device_id,
        PROTOCOL_VERSION,
        &shared.certificate,
        Some(&expected),
    ) {
        Ok(connection) => connection,
        Err(_) => return,
    };

    if let Some(device) = shared.trusted(&device_id) {
        shared.emit(LinkEvent::Paired {
            device: device.clone(),
        });
    }
    shared.emit(LinkEvent::Connected {
        device_id: device_id.clone(),
    });
    monitor(shared, connection, device_id);
}

/// Turn a plugin packet into a link event, honouring the plugin switches.
fn dispatch(shared: &Arc<Shared>, device_id: &str, packet: Packet) {
    use crate::core::plugins::Plugin;

    match packet.kind.as_str() {
        plugins::PACKET_TYPE_BATTERY => {
            if !shared.plugin_enabled(Plugin::Battery) {
                return;
            }
            if let Some(battery) = Battery::parse(&packet) {
                shared.emit(LinkEvent::Battery {
                    device_id: device_id.to_owned(),
                    battery,
                });
            }
        }
        plugins::PACKET_TYPE_CONNECTIVITY => {
            if !shared.plugin_enabled(Plugin::Connectivity) {
                return;
            }
            if let Some(connectivity) = Connectivity::parse(&packet) {
                shared.emit(LinkEvent::Connectivity {
                    device_id: device_id.to_owned(),
                    connectivity,
                });
            }
        }
        plugins::PACKET_TYPE_PING => {
            if !shared.plugin_enabled(Plugin::FindPhone) {
                return;
            }
            shared.emit(LinkEvent::Ping {
                device_id: device_id.to_owned(),
                message: packet.body_str("message").map(str::to_owned),
            });
        }
        plugins::PACKET_TYPE_NOTIFICATION => {
            if !shared.plugin_enabled(Plugin::Notifications) {
                return;
            }
            if let Some(update) = NotificationUpdate::parse(&packet) {
                shared.emit(LinkEvent::Notification {
                    device_id: device_id.to_owned(),
                    update,
                });
            }
        }
        plugins::PACKET_TYPE_CLIPBOARD => {
            if !shared.plugin_enabled(Plugin::Clipboard) {
                return;
            }
            if let Some(content) = plugins::clipboard_text(&packet) {
                shared.emit(LinkEvent::Clipboard {
                    device_id: device_id.to_owned(),
                    content,
                });
            }
        }
        plugins::PACKET_TYPE_TELEPHONY => {
            if !shared.plugin_enabled(Plugin::Telephony) {
                return;
            }
            if let Some(call) = Call::parse(&packet) {
                shared.emit(LinkEvent::Call {
                    device_id: device_id.to_owned(),
                    call,
                });
            }
        }
        plugins::PACKET_TYPE_SMS_MESSAGES => {
            if !shared.plugin_enabled(Plugin::Messages) {
                return;
            }
            if let Some(messages) = plugins::sms_messages(&packet) {
                shared.emit(LinkEvent::Sms {
                    device_id: device_id.to_owned(),
                    messages,
                });
            }
        }
        _ => {}
    }
}

fn bind_listener() -> Result<(TcpListener, u16), String> {
    for port in TCP_PORT_MIN..=TCP_PORT_MAX {
        match TcpListener::bind((Ipv4Addr::UNSPECIFIED, port)) {
            Ok(listener) => return Ok((listener, port)),
            Err(error) if error.kind() == std::io::ErrorKind::AddrInUse => continue,
            Err(error) => {
                return Err(format!("TCP port {port}: {error}"));
            }
        }
    }

    Err(format!(
        "no free KDE Connect port between {TCP_PORT_MIN} and {TCP_PORT_MAX}"
    ))
}

fn unix_now() -> i64 {
    SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .map(|duration| duration.as_secs() as i64)
        .unwrap_or(0)
}

/// Whether a pairing timestamp is inside KDE's accepted window.
pub fn timestamp_is_plausible(timestamp: i64, now: i64) -> bool {
    (now - timestamp).abs() <= PAIRING_TIMESTAMP_SLACK
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn pairing_timestamps_must_be_close() {
        let now = 1_700_000_000;
        assert!(timestamp_is_plausible(now, now));
        assert!(timestamp_is_plausible(now - 1799, now));
        assert!(!timestamp_is_plausible(now - 1801, now));
        assert!(!timestamp_is_plausible(now + 1801, now));
    }

    #[test]
    fn the_pair_packet_matches_kdes_shape() {
        let packet = Packet::new(
            PACKET_TYPE_PAIR,
            json!({"pair": true, "timestamp": 1_700_000_000}),
        );
        assert_eq!(packet.kind, "kdeconnect.pair");
        assert_eq!(
            packet.body.get("pair").and_then(|v| v.as_bool()),
            Some(true)
        );
        assert_eq!(packet.body_i64("timestamp"), Some(1_700_000_000));
    }
}
