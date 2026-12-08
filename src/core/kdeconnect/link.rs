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

use std::collections::{HashMap, HashSet};
use std::net::{Ipv4Addr, SocketAddr, TcpListener, TcpStream};
use std::path::PathBuf;
use std::sync::atomic::{AtomicBool, AtomicU64, Ordering};
use std::sync::mpsc::{self, Sender as CommandSender};
use std::sync::{Arc, Mutex};
use std::thread::{self, JoinHandle};
use std::time::{Duration, SystemTime, UNIX_EPOCH};

use async_channel::Sender;
use serde_json::json;

use crate::core::commands::Commands;
use crate::core::kdeconnect::cert::{self, Certificate};
use crate::core::kdeconnect::discovery::{self, Discovery, DiscoveryEvent};
use crate::core::kdeconnect::identity::{
    Identity, PROTOCOL_VERSION, Packet, Peer, TCP_PORT_MAX, TCP_PORT_MIN,
};
use crate::core::kdeconnect::mpris;
use crate::core::kdeconnect::plugins::{
    self, Battery, Call, Connectivity, NotificationUpdate, SmsMessage,
};
use crate::core::kdeconnect::runcommand::{self, RunCommandHost};
use crate::core::kdeconnect::share::{self, ShareUpdate};
use crate::core::kdeconnect::store::LinkSettings;
use crate::core::kdeconnect::transport::{self, Connection, Received};
use crate::core::kdeconnect::trust::{TrustedDevice, TrustedDevices};
use crate::core::plugins::{Plugin, Plugins};
use crate::core::remote_input::{self, MousepadEvent};

pub const PACKET_TYPE_PAIR: &str = "kdeconnect.pair";

/// KDE rejects pairing requests whose clocks differ by more than 30 minutes.
const PAIRING_TIMESTAMP_SLACK: i64 = 1800;
/// How long to wait for the phone to answer a pairing request.
const PAIRING_TIMEOUT: Duration = Duration::from_secs(60);
/// How long the user has to accept a request that came from the phone.
const INCOMING_DECISION_TIMEOUT: Duration = Duration::from_secs(120);
/// How many unpaired phones may hold a connection open at once
/// (`LanLinkProvider.MAX_UNPAIRED_CONNECTIONS`).
const MAX_UNPAIRED_CONNECTIONS: usize = 8;
/// Read timeout on a connected link, so stop flags and commands are serviced.
const LINK_READ_TIMEOUT: Duration = Duration::from_secs(1);

#[derive(Clone, Debug, PartialEq)]
pub enum LinkEvent {
    /// A device announced itself on the network.
    Peer(Peer),
    /// Tumbu asked the phone to pair and is waiting for the answer. The
    /// verification key is the same eight hex digits the phone shows; the
    /// user compares them before accepting.
    Pairing {
        device_name: String,
        verification_key: String,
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
    /// The phone sent trackpad or keyboard input.
    Mousepad {
        device_id: String,
        events: Vec<MousepadEvent>,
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
    /// The phone asked to configure the commands offered to it (KDE's
    /// RunCommand `setup` packet); the UI opens the Commands dialog.
    CommandSetup {
        device_id: String,
    },
    /// Discovery or the TCP listener cannot run.
    Unavailable(String),
}

struct Pending {
    decision: mpsc::Sender<bool>,
}

/// Keeps the map of phones waiting on a connection they opened clean, however
/// the connection ends.
struct IncomingGuard {
    shared: Arc<Shared>,
    device_id: String,
    generation: u64,
}

impl Drop for IncomingGuard {
    fn drop(&mut self) {
        if let Ok(mut incoming) = self.shared.incoming.lock() {
            // A newer connection for the same phone may have replaced this
            // entry; only remove our own.
            let current = incoming
                .get(&self.device_id)
                .map(|(generation, _)| *generation);
            if current == Some(self.generation) {
                incoming.remove(&self.device_id);
            }
        }
    }
}

struct Shared {
    identity: Identity,
    /// Packet types advertised in the identity, rebuilt when a plugin switch
    /// changes. The base identity stays immutable.
    capabilities: Mutex<(Vec<String>, Vec<String>)>,
    plugins: Mutex<Plugins>,
    certificate: Certificate,
    trust: Mutex<TrustedDevices>,
    /// App icons by the phone's `payloadHash`, so a notification update
    /// without a repeated payload still has its icon.
    icons: Mutex<HashMap<String, Vec<u8>>>,
    events: Sender<LinkEvent>,
    pending: Mutex<HashMap<String, Pending>>,
    /// Phones whose connection is open but that are not paired yet; the UI
    /// asks to pair by sending on the matching channel. The generation tells
    /// a replaced connection from the current one.
    incoming: Mutex<HashMap<String, (u64, CommandSender<()>)>>,
    /// Devices whose initial plugin requests were already sent. A phone swaps
    /// its socket on every announcement, but that is not a new connection, so
    /// ask for the notification list, the SMS conversations and the command
    /// list only once until the phone really goes offline.
    initialized: Mutex<HashSet<String>>,
    /// Addresses that already answered; the announcement is repeated to them
    /// directly, because broadcasts are dropped on some networks.
    known_addresses: Arc<Mutex<HashSet<Ipv4Addr>>>,
    /// Packet senders for established links, used to unpair politely. A phone
    /// may replace its link, so the generation guards against an old
    /// connection removing the new one.
    links: Mutex<HashMap<String, (u64, CommandSender<Packet>)>>,
    next_generation: AtomicU64,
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
        // Persisted addresses make a paired phone reachable after a restart
        // even on a network that drops discovery broadcasts.
        let known_addresses = Arc::new(Mutex::new(settings.peers.iter().copied().collect()));

        let shared = Arc::new(Shared {
            identity,
            capabilities: Mutex::new(capabilities),
            plugins: Mutex::new(plugins),
            certificate,
            trust: Mutex::new(TrustedDevices::load()),
            icons: Mutex::new(HashMap::new()),
            events,
            pending: Mutex::new(HashMap::new()),
            incoming: Mutex::new(HashMap::new()),
            initialized: Mutex::new(HashSet::new()),
            known_addresses: Arc::clone(&known_addresses),
            links: Mutex::new(HashMap::new()),
            next_generation: AtomicU64::new(1),
        });

        let stop = Arc::new(AtomicBool::new(false));
        let accept_thread = start_accepting(Arc::clone(&shared), listener, Arc::clone(&stop));

        let (discovery_sender, discovery_receiver) = async_channel::unbounded();
        let discovery =
            Discovery::start(shared.identity(), port, discovery_sender, known_addresses);
        let discovery_forwarder = {
            let shared = Arc::clone(&shared);
            thread::spawn(move || {
                while let Ok(event) = discovery_receiver.recv_blocking() {
                    match event {
                        DiscoveryEvent::Peer(peer) => {
                            if let std::net::IpAddr::V4(address) = peer.address
                                && !discovery::is_local_ipv4(address)
                            {
                                LinkSettings::remember(address);
                            }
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

    /// Send the announcement straight to one address (the Link page's
    /// Connect by IP), and keep doing it on every interval.
    pub fn announce_to(&self, address: Ipv4Addr) {
        if let Ok(mut known) = self.shared.known_addresses.lock() {
            known.insert(address);
        }
        self.scan_now();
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

    /// Ring every connected phone. Android's FindMyPhone plugin listens for
    /// `kdeconnect.findmyphone.request`; `kdeconnect.ping` is the unrelated
    /// phone -> computer notification.
    pub fn ping(&self) {
        self.broadcast(Packet::new(
            plugins::PACKET_TYPE_FINDMYPHONE_REQUEST,
            json!({}),
        ));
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

    /// Tell every connected phone which commands it may run on this computer.
    pub fn publish_commands(&self) {
        let commands = Commands::load();
        self.broadcast(runcommand::command_list_packet(&commands));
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
            for (_, link) in links.values() {
                let _ = link.send(packet.clone());
            }
        }
    }

    /// Send files to the connected phone over the KDE Connect share plugin.
    ///
    /// The batch runs on its own thread; progress arrives on `updates`.
    /// The phone chooses the destination (its share plugin uses Downloads).
    /// Whether a paired phone is currently connected over the link.
    pub fn connected(&self) -> bool {
        self.shared
            .links
            .lock()
            .map(|links| !links.is_empty())
            .unwrap_or(false)
    }

    pub fn share_files(
        &self,
        paths: Vec<PathBuf>,
        updates: Sender<ShareUpdate>,
    ) -> Result<(), String> {
        if paths.is_empty() {
            return Err("No files to send.".to_owned());
        }
        if !self.shared.plugin_enabled(Plugin::Share) {
            return Err("The Share plugin is off.".to_owned());
        }

        let device_id = self
            .shared
            .links
            .lock()
            .map_err(|_| "The companion link is unavailable.".to_owned())?
            .keys()
            .next()
            .cloned()
            .ok_or_else(|| "No phone is connected over the companion link.".to_owned())?;
        let expected = expected_certificate(&self.shared, &device_id)
            .ok_or_else(|| "The phone is not paired.".to_owned())?;

        let shared = Arc::clone(&self.shared);
        thread::spawn(move || {
            let sender = shared
                .links
                .lock()
                .ok()
                .and_then(|links| links.get(&device_id).map(|(_, sender)| sender.clone()));
            let Some(sender) = sender else {
                return;
            };
            let send = move |packet: Packet| sender.send(packet).is_ok();
            share::run(&shared.certificate, expected, &paths, &updates, send);
        });

        Ok(())
    }

    pub fn trusted(&self) -> Vec<TrustedDevice> {
        self.shared
            .trust
            .lock()
            .map(|trust| trust.all().to_vec())
            .unwrap_or_default()
    }

    /// Ask the phone to pair. Runs on its own thread so the UI stays live.
    /// Android answers a discovery announcement by opening the connection, so
    /// when there is no port to dial the request goes over that connection.
    pub fn pair(&self, peer: Peer) {
        if peer.tcp_port != 0 {
            let shared = Arc::clone(&self.shared);
            thread::spawn(move || pair_with(&shared, peer));
            return;
        }

        let requested = self
            .shared
            .incoming
            .lock()
            .ok()
            .and_then(|incoming| {
                incoming
                    .get(&peer.identity.device_id)
                    .map(|(_, sender)| sender.send(()).is_ok())
            })
            .unwrap_or(false);
        if !requested {
            self.shared.emit(LinkEvent::PairFailed {
                message: "The phone is not connected to Tumbu right now; open KDE Connect on it and try again."
                    .to_owned(),
            });
        }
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
                && let Some((_, link)) = links.get(device_id)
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

    if perform_pairing(
        shared,
        &mut connection,
        &target_id,
        &peer.identity.device_name,
    ) {
        monitor(shared, connection, target_id);
    }
}

/// Ask the phone to pair over an open link and wait for its answer. Both
/// sides call [`finish_pairing`] after accepting, so the same exchange works
/// whether Tumbu or the phone opened the connection.
fn perform_pairing(
    shared: &Arc<Shared>,
    connection: &mut Connection,
    target_id: &str,
    device_name: &str,
) -> bool {
    let timestamp = unix_now();
    shared.emit(LinkEvent::Pairing {
        device_name: device_name.to_owned(),
        verification_key: cert::verification_key(
            shared.certificate.x509(),
            connection.peer_certificate(),
            timestamp,
        ),
    });

    let request = Packet::new(
        PACKET_TYPE_PAIR,
        json!({"pair": true, "timestamp": timestamp}),
    );
    if let Err(error) = connection.send(&request) {
        shared.emit(LinkEvent::PairFailed { message: error });
        return false;
    }

    let deadline = SystemTime::now() + PAIRING_TIMEOUT;
    loop {
        if SystemTime::now() > deadline {
            let _ = connection.send(&Packet::new(PACKET_TYPE_PAIR, json!({"pair": false})));
            shared.emit(LinkEvent::PairFailed {
                message: "The phone did not answer the pairing request.".to_owned(),
            });
            return false;
        }

        match connection.receive() {
            Ok(Received::Packet(packet)) if packet.kind == PACKET_TYPE_PAIR => {
                let wants_pair = packet
                    .body
                    .get("pair")
                    .and_then(serde_json::Value::as_bool)
                    .unwrap_or(false);
                if wants_pair {
                    if finish_pairing(shared, connection, device_name.to_owned()) {
                        shared.emit(LinkEvent::Connected {
                            device_id: target_id.to_owned(),
                        });
                        return true;
                    }
                    return false;
                }
                shared.emit(LinkEvent::PairFailed {
                    message: "The phone rejected the pairing request.".to_owned(),
                });
                return false;
            }
            Ok(Received::Packet(_)) | Ok(Received::Timeout) => continue,
            Ok(Received::Closed) => {
                shared.emit(LinkEvent::PairFailed {
                    message: "The phone closed the connection before pairing finished.".to_owned(),
                });
                return false;
            }
            Err(error) => {
                shared.emit(LinkEvent::PairFailed { message: error });
                return false;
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

    // Cap the phones held open at once, like Android's MAX_UNPAIRED_CONNECTIONS.
    if shared
        .incoming
        .lock()
        .map(|incoming| incoming.len() >= MAX_UNPAIRED_CONNECTIONS)
        .unwrap_or(false)
    {
        return;
    }

    // The Link page pairs through this channel while the phone waits.
    let generation = shared.next_generation.fetch_add(1, Ordering::Relaxed);
    let (request_sender, request_receiver) = mpsc::channel::<()>();
    if let Ok(mut incoming) = shared.incoming.lock() {
        incoming.insert(device_id.clone(), (generation, request_sender));
    }
    let _guard = IncomingGuard {
        shared: Arc::clone(shared),
        device_id: device_id.clone(),
        generation,
    };

    let deadline = SystemTime::now() + INCOMING_DECISION_TIMEOUT;
    loop {
        if SystemTime::now() > deadline {
            return;
        }

        if request_receiver.try_recv().is_ok() {
            if perform_pairing(shared, &mut connection, &device_id, &device_name) {
                monitor(shared, connection, device_id);
            }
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
    let generation = shared.next_generation.fetch_add(1, Ordering::Relaxed);
    let (sender, receiver) = mpsc::channel();
    if let Ok(mut links) = shared.links.lock() {
        links.insert(device_id.clone(), (generation, sender.clone()));
    }

    // Commands the phone may run here; the phone also asks for the list when
    // its plugin starts, which is handled below.
    let runcommand_host = {
        let sender = sender.clone();
        RunCommandHost::new(Arc::new(move |packet| {
            let _ = sender.send(packet);
        }))
    };

    connection.set_read_timeout(LINK_READ_TIMEOUT);

    // A socket swap is not a new connection: ask for the bulk lists only when
    // this device really connected (cleared on Disconnected).
    let first = shared
        .initialized
        .lock()
        .map(|mut initialized| initialized.insert(device_id.clone()))
        .unwrap_or(false);

    if first && shared.plugin_enabled(crate::core::plugins::Plugin::Multimedia) {
        let packet = mpris::player_list_packet();
        let count = packet
            .body
            .get("playerList")
            .and_then(serde_json::Value::as_array)
            .map(Vec::len)
            .unwrap_or(0);
        eprintln!("mpris: sending {count} player(s)");
        let _ = connection.send(&packet);
    }

    if first
        && (shared.plugin_enabled(crate::core::plugins::Plugin::RemoteInput)
            || shared.plugin_enabled(crate::core::plugins::Plugin::Presentation))
    {
        // Tell the phone this side can inject keyboard input.
        let _ = connection.send(&Packet::new(
            plugins::PACKET_TYPE_MOUSEPAD_KEYBOARDSTATE,
            json!({"state": true}),
        ));
    }

    if first && shared.plugin_enabled(crate::core::plugins::Plugin::Notifications) {
        // The phone pushes new notifications but only sends the ones that
        // were already showing when we ask for them.
        let _ = connection.send(&Packet::new(
            plugins::PACKET_TYPE_NOTIFICATION_REQUEST,
            json!({"request": true}),
        ));
    }
    if first && shared.plugin_enabled(crate::core::plugins::Plugin::Messages) {
        // One packet per conversation with its newest message.
        let _ = connection.send(&Packet::new(
            plugins::PACKET_TYPE_SMS_REQUEST_CONVERSATIONS,
            json!({}),
        ));
    }
    if first && shared.plugin_enabled(crate::core::plugins::Plugin::Commands) {
        // KDE's RunCommandPlugin::connected() sends the list right away.
        let _ = connection.send(&runcommand::command_list_packet(&Commands::load()));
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
            Ok(Received::Packet(packet))
                if packet.kind == plugins::PACKET_TYPE_RUNCOMMAND_REQUEST =>
            {
                handle_runcommand(shared, &runcommand_host, &device_id, &packet);
            }
            Ok(Received::Packet(packet)) if packet.kind == plugins::PACKET_TYPE_MPRIS_REQUEST => {
                if shared.plugin_enabled(Plugin::Multimedia) {
                    for reply in mpris::handle_request(&packet) {
                        let _ = connection.send(&reply);
                    }
                }
            }
            Ok(Received::Packet(packet)) => dispatch(shared, &device_id, packet, &connection),
            Ok(Received::Timeout) => {}
            Ok(Received::Closed) | Err(_) => break,
        }
    }

    // Only report the link as gone when no newer connection replaced it.
    let replaced = if let Ok(mut links) = shared.links.lock() {
        let current = links.get(&device_id).map(|(generation, _)| *generation);
        if current == Some(generation) {
            links.remove(&device_id);
        }
        current != Some(generation)
    } else {
        false
    };
    if !replaced {
        if let Ok(mut initialized) = shared.initialized.lock() {
            initialized.remove(&device_id);
        }
        shared.emit(LinkEvent::Disconnected {
            device_id: device_id.clone(),
        });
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

/// Answer the phone's RunCommand requests: send the list, run an offered
/// command here, open the Commands dialog, or stop running commands.
fn handle_runcommand(
    shared: &Arc<Shared>,
    host: &RunCommandHost,
    device_id: &str,
    packet: &Packet,
) {
    if !shared.plugin_enabled(Plugin::Commands) {
        return;
    }

    let flag = |name: &str| {
        packet
            .body
            .get(name)
            .and_then(serde_json::Value::as_bool)
            .unwrap_or(false)
    };

    if flag("requestCommandList") {
        host.send_command_list();
    } else if let Some(key) = packet.body_str("key") {
        host.run(key);
    } else if flag("setup") {
        shared.emit(LinkEvent::CommandSetup {
            device_id: device_id.to_owned(),
        });
    } else if flag("stop") {
        host.stop_all();
    }
}

/// Turn a plugin packet into a link event, honouring the plugin switches.
fn dispatch(shared: &Arc<Shared>, device_id: &str, packet: Packet, connection: &Connection) {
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
            let icon = notification_icon(shared, device_id, &packet, connection.peer_address());
            if let Some(mut update) = NotificationUpdate::parse(&packet) {
                if let NotificationUpdate::Posted(notification) = &mut update {
                    notification.icon = icon;
                }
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
        plugins::PACKET_TYPE_PRESENTER => {
            if !shared.plugin_enabled(Plugin::Presentation) {
                return;
            }
            if let Some(events) = remote_input::parse_presenter(&packet) {
                shared.emit(LinkEvent::Mousepad {
                    device_id: device_id.to_owned(),
                    events,
                });
            }
        }
        plugins::PACKET_TYPE_MOUSEPAD_REQUEST => {
            if !shared.plugin_enabled(Plugin::RemoteInput)
                && !shared.plugin_enabled(Plugin::Presentation)
            {
                return;
            }
            if let Some(events) = remote_input::parse(&packet) {
                shared.emit(LinkEvent::Mousepad {
                    device_id: device_id.to_owned(),
                    events,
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

/// Fetch or reuse the app icon attached to a notification. The phone sends
/// the PNG as a payload and repeats only `payloadHash` on updates, so the
/// cache matters for every later update of the same app.
fn notification_icon(
    shared: &Arc<Shared>,
    device_id: &str,
    packet: &Packet,
    address: Option<SocketAddr>,
) -> Option<Vec<u8>> {
    let hash = packet.body_str("payloadHash").map(str::to_owned);
    if let Some(hash) = &hash
        && let Ok(cache) = shared.icons.lock()
        && let Some(bytes) = cache.get(hash)
    {
        return Some(bytes.clone());
    }

    let size = packet.payload_size?;
    if !(1..=1024 * 1024).contains(&size) {
        return None;
    }
    let port = packet
        .payload_transfer_info
        .as_ref()?
        .get("port")?
        .as_u64()?;
    let port = u16::try_from(port).ok()?;
    let expected = expected_certificate(shared, device_id)?;
    let bytes = transport::connect_payload(
        address?,
        &shared.certificate,
        &expected,
        port,
        size as usize,
    )
    .ok()?;

    if let Some(hash) = hash
        && let Ok(mut cache) = shared.icons.lock()
    {
        if cache.len() >= 64 {
            cache.clear();
        }
        cache.insert(hash, bytes.clone());
    }
    Some(bytes)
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
