// SPDX-License-Identifier: GPL-3.0-or-later

//! UDP discovery for the companion link.
//!
//! KDE Connect devices find each other on UDP port 1716 by sending their
//! identity packet as a broadcast (`LanLinkProvider::broadcastIdentity`). A
//! device that receives an identity from someone else answers with its own,
//! which is what makes a phone show a new computer in its device list.
//!
//! Other KDE Connect implementations, including GSConnect, already hold the
//! port, so the socket is bound with `SO_REUSEADDR` and `SO_REUSEPORT`: both
//! programs receive the announcements.
//!
//! Core stays free of GTK imports; the UI owns the receiver and renders the
//! [`Peer`] values.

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

/// A short read timeout keeps the stop flag responsive.
const READ_TIMEOUT: Duration = Duration::from_millis(500);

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
    pub fn start(identity: Identity, tcp_port: u16, sender: Sender<DiscoveryEvent>) -> Self {
        let stop = Arc::new(AtomicBool::new(false));
        let announce = Arc::new(AtomicBool::new(true));
        let announcement = Arc::new(Mutex::new(identity.discovery_packet(tcp_port).to_bytes()));
        let own_id = identity.device_id.clone();
        let thread = {
            let stop = Arc::clone(&stop);
            let announce = Arc::clone(&announce);
            let announcement = Arc::clone(&announcement);
            thread::spawn(move || run(announcement, own_id, sender, stop, announce))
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
) {
    let socket = match bind_socket() {
        Ok(socket) => socket,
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
            let announcement = announcement
                .lock()
                .map(|announcement| announcement.clone())
                .unwrap_or_default();
            broadcast(&socket, &announcement);
            last_broadcast = Some(Instant::now());
        }

        match socket.recv_from(&mut buffer) {
            Ok((length, peer)) => {
                let Some(peer) = peer_from_discovery(&buffer[..length], peer.ip(), &own_id) else {
                    continue;
                };

                // Answer directly so the phone learns about Tumbu as well.
                let announcement = announcement
                    .lock()
                    .map(|announcement| announcement.clone())
                    .unwrap_or_default();
                let _ = socket.send_to(&announcement, SocketAddr::new(peer.address, UDP_PORT));
                let _ = sender.send_blocking(DiscoveryEvent::Peer(peer));
            }
            Err(error)
                if error.kind() == std::io::ErrorKind::WouldBlock
                    || error.kind() == std::io::ErrorKind::TimedOut => {}
            Err(_) => {}
        }
    }
}

fn bind_socket() -> Result<UdpSocket, String> {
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
        .bind(&SocketAddr::from((Ipv4Addr::UNSPECIFIED, UDP_PORT)).into())
        .map_err(|error| format!("UDP port {UDP_PORT}: {error}"))?;
    socket
        .set_read_timeout(Some(READ_TIMEOUT))
        .map_err(|error| format!("UDP timeout: {error}"))?;

    Ok(socket.into())
}

fn broadcast(socket: &UdpSocket, announcement: &[u8]) {
    // The limited broadcast address reaches the local network on every
    // interface without having to enumerate them.
    let _ = socket.send_to(
        announcement,
        SocketAddr::from((Ipv4Addr::BROADCAST, UDP_PORT)),
    );
}
