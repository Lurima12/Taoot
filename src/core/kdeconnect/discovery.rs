// SPDX-License-Identifier: GPL-3.0-or-later

//! UDP discovery for the companion link.
//!
//! KDE Connect devices find each other on UDP port 1716 by sending their
//! identity packet as a broadcast (`LanLinkProvider::broadcastIdentity`). A
//! device that receives an identity from someone else answers with its own,
//! which is what makes a phone show a new computer in its device list.
//!
//! Other KDE Connect implementations, including GSConnect, already hold the
//! port, so the sockets are bound with `SO_REUSEADDR` and `SO_REUSEPORT`.
//! The announcement is sent from a socket bound to each local address, like
//! `LanLinkProvider::sendUdpDiscoveryPacket`: on a machine that also has
//! docker or a VPN, a broadcast sent from the wildcard socket can leave
//! through the wrong interface and never reach the phone. Those same sockets
//! receive a KDE Connect desktop's unicast reply, which is handed to only one
//! of the sockets sharing the port; without them the reply could disappear
//! into GSConnect.
//!
//! Android does not reply this way: it opens a TCP connection to the
//! `tcpPort` in our announcement, and [`crate::core::kdeconnect::link`]
//! learns the phone from that first packet instead.
//!
//! Core stays free of GTK imports; the UI owns the receiver and renders the
//! [`Peer`] values.

use std::collections::HashSet;
use std::net::{Ipv4Addr, SocketAddr, UdpSocket};
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::{Arc, Mutex};
use std::thread::{self, JoinHandle};
use std::time::{Duration, Instant};

use async_channel::Sender;
use socket2::{Domain, Protocol, Socket, Type};

use crate::core::kdeconnect::identity::{Identity, Peer, UDP_PORT, peer_from_discovery};

/// KDE's own broadcast interval for a device nobody is connected to.
const BROADCAST_INTERVAL: Duration = Duration::from_secs(10);

/// How often the stop flag and the broadcast clock are checked.
const POLL_INTERVAL: Duration = Duration::from_millis(100);

/// The largest identity packet KDE accepts (8 KiB).
const BUFFER_SIZE: usize = 8192;

#[derive(Clone, Debug, PartialEq, Eq)]
pub enum DiscoveryEvent {
    /// A device announced itself on the network.
    Peer(Peer),
    /// Discovery cannot run, for example because the socket cannot be bound.
    Unavailable(String),
}

/// A running discovery thread.
pub struct Discovery {
    stop: Arc<AtomicBool>,
    announce: Arc<AtomicBool>,
    /// The current announcement, replaced when the plugin switches change.
    announcement: Arc<Mutex<Vec<u8>>>,
    tcp_port: u16,
    thread: Option<JoinHandle<()>>,
}

impl Discovery {
    /// Announce this identity on the network and listen for other devices.
    ///
    /// `tcp_port` is the port the phone should connect to for TLS; it is part
    /// of every announcement.
    /// `targets` holds addresses Tumbu has already heard from or connected
    /// to; they get the announcement directly, because some access points and
    /// phones drop broadcasts.
    pub fn start(
        identity: Identity,
        tcp_port: u16,
        sender: Sender<DiscoveryEvent>,
        targets: Arc<Mutex<HashSet<Ipv4Addr>>>,
    ) -> Self {
        let stop = Arc::new(AtomicBool::new(false));
        let announce = Arc::new(AtomicBool::new(true));
        let announcement = Arc::new(Mutex::new(identity.discovery_packet(tcp_port).to_bytes()));
        let own_id = identity.device_id.clone();
        let thread = {
            let stop = Arc::clone(&stop);
            let announce = Arc::clone(&announce);
            let announcement = Arc::clone(&announcement);
            thread::spawn(move || run(announcement, own_id, sender, stop, announce, targets))
        };

        Self {
            stop,
            announce,
            announcement,
            tcp_port,
            thread: Some(thread),
        }
    }

    /// Replace the announcement after a plugin switch changed the
    /// capabilities, and broadcast it immediately.
    pub fn set_identity(&self, identity: Identity) {
        if let Ok(mut announcement) = self.announcement.lock() {
            *announcement = identity.discovery_packet(self.tcp_port).to_bytes();
        }
        self.announce.store(true, Ordering::Relaxed);
    }

    /// Ask the thread to announce right away instead of waiting for the next
    /// interval; used by the "Scan now" button.
    pub fn scan_now(&self) {
        self.announce.store(true, Ordering::Relaxed);
    }
}

impl Drop for Discovery {
    fn drop(&mut self) {
        self.stop.store(true, Ordering::Relaxed);
        if let Some(thread) = self.thread.take() {
            let _ = thread.join();
        }
    }
}

fn run(
    announcement: Arc<Mutex<Vec<u8>>>,
    own_id: String,
    sender: Sender<DiscoveryEvent>,
    stop: Arc<AtomicBool>,
    announce: Arc<AtomicBool>,
    targets: Arc<Mutex<HashSet<Ipv4Addr>>>,
) {
    let (wildcard, locals) = match bind_sockets() {
        Ok(sockets) => sockets,
        Err(error) => {
            let _ = sender.send_blocking(DiscoveryEvent::Unavailable(error));
            return;
        }
    };

    let mut last_broadcast: Option<Instant> = None;
    let mut buffer = [0u8; BUFFER_SIZE];

    while !stop.load(Ordering::Relaxed) {
        let requested = announce.swap(false, Ordering::Relaxed);
        if requested || last_broadcast.is_none_or(|sent| sent.elapsed() >= BROADCAST_INTERVAL) {
            let announcement = current_announcement(&announcement);
            broadcast(&wildcard, &locals, &announcement);
            // Some networks drop broadcasts; repeat it directly to every
            // address we have already heard from.
            if let Ok(targets) = targets.lock() {
                for address in targets.iter() {
                    let _ = wildcard.send_to(
                        &announcement,
                        SocketAddr::new(std::net::IpAddr::V4(*address), UDP_PORT),
                    );
                }
            }
            last_broadcast = Some(Instant::now());
        }

        for socket in locals.iter().chain(std::iter::once(&wildcard)) {
            loop {
                match socket.recv_from(&mut buffer) {
                    Ok((length, peer)) => {
                        let Some(peer) = peer_from_discovery(&buffer[..length], peer.ip(), &own_id)
                        else {
                            continue;
                        };

                        // Answer directly so the phone learns about Tumbu as well.
                        if let std::net::IpAddr::V4(address) = peer.address
                            && !is_local_ipv4(address)
                            && let Ok(mut targets) = targets.lock()
                        {
                            targets.insert(address);
                        }
                        let announcement = current_announcement(&announcement);
                        let _ = wildcard
                            .send_to(&announcement, SocketAddr::new(peer.address, UDP_PORT));
                        let _ = sender.send_blocking(DiscoveryEvent::Peer(peer));
                    }
                    Err(error) if error.kind() == std::io::ErrorKind::WouldBlock => break,
                    Err(_) => break,
                }
            }
        }

        thread::sleep(POLL_INTERVAL);
    }
}

fn current_announcement(announcement: &Mutex<Vec<u8>>) -> Vec<u8> {
    announcement
        .lock()
        .map(|announcement| announcement.clone())
        .unwrap_or_default()
}

/// Bind the wildcard socket (broadcast receive, unicast replies) and one
/// socket per local address. The local sockets receive unicast replies and
/// send the announcement bound to their interface, which is the only way a
/// broadcast reliably leaves on the Wi-Fi interface when the machine also has
/// docker or a VPN (`LanLinkProvider::sendUdpDiscoveryPacket`).
fn bind_sockets() -> Result<(UdpSocket, Vec<UdpSocket>), String> {
    let wildcard = bind_socket(Ipv4Addr::UNSPECIFIED)?;
    let locals = local_ipv4_addresses()
        .into_iter()
        .filter_map(|address| bind_socket(address).ok())
        .collect();

    Ok((wildcard, locals))
}

fn bind_socket(address: Ipv4Addr) -> Result<UdpSocket, String> {
    let socket = Socket::new(Domain::IPV4, Type::DGRAM, Some(Protocol::UDP))
        .map_err(|error| format!("UDP socket: {error}"))?;
    socket
        .set_reuse_address(true)
        .and_then(|()| socket.set_reuse_port(true))
        .map_err(|error| format!("UDP options: {error}"))?;
    socket
        .set_broadcast(true)
        .map_err(|error| format!("UDP broadcast: {error}"))?;
    socket
        .bind(&SocketAddr::from((address, UDP_PORT)).into())
        .map_err(|error| format!("UDP port {UDP_PORT}: {error}"))?;
    socket
        .set_nonblocking(true)
        .map_err(|error| format!("UDP mode: {error}"))?;

    Ok(socket.into())
}

/// Whether an address belongs to this machine. A peer on the same host (for
/// example GSConnect) must not be remembered as a phone address.
pub fn is_local_ipv4(address: Ipv4Addr) -> bool {
    local_ipv4_addresses().contains(&address)
}

/// Every non-loopback IPv4 address of this machine, so unicast discovery
/// replies addressed to any interface are read here.
fn local_ipv4_addresses() -> Vec<Ipv4Addr> {
    let mut addresses = Vec::new();
    let mut interfaces: *mut libc::ifaddrs = std::ptr::null_mut();

    // SAFETY: getifaddrs fills a list that is released with freeifaddrs below.
    if unsafe { libc::getifaddrs(&mut interfaces) } != 0 {
        return addresses;
    }

    let mut current = interfaces;
    while !current.is_null() {
        // SAFETY: every node comes from getifaddrs and stays alive until the
        // freeifaddrs call at the end.
        let entry = unsafe { &*current };
        if !entry.ifa_addr.is_null() {
            let family = i32::from(unsafe { (*entry.ifa_addr).sa_family });
            if family == libc::AF_INET {
                // SAFETY: sa_family said AF_INET, so the address is a sockaddr_in.
                let address = unsafe { &*(entry.ifa_addr.cast::<libc::sockaddr_in>()) };
                let address = Ipv4Addr::from(u32::from_be(address.sin_addr.s_addr));
                if !address.is_loopback()
                    && !address.is_unspecified()
                    && !address.is_link_local()
                    && !addresses.contains(&address)
                {
                    addresses.push(address);
                }
            }
        }
        current = unsafe { (*current).ifa_next };
    }

    unsafe { libc::freeifaddrs(interfaces) };
    addresses
}

fn broadcast(wildcard: &UdpSocket, locals: &[UdpSocket], announcement: &[u8]) {
    let target = SocketAddr::from((Ipv4Addr::BROADCAST, UDP_PORT));
    if locals.is_empty() {
        let _ = wildcard.send_to(announcement, target);
        return;
    }

    for socket in locals {
        let _ = socket.send_to(announcement, target);
    }
}
