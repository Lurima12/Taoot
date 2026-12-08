// SPDX-License-Identifier: GPL-3.0-or-later

//! The TLS connection between Taoot and the phone.
//!
//! The handshake follows KDE Connect's LAN link, including its unusual TLS
//! roles (`LanLinkProvider::tcpSocketConnected`): the side that opens the TCP
//! socket sends an unencrypted identity packet and then becomes the TLS
//! **server**; the side that accepts the socket reads that packet and becomes
//! the TLS **client**. After the handshake both sides send their full identity
//! packet, then every packet is one JSON line.
//!
//! Certificates are self-signed. An unpaired device is accepted for the
//! pairing exchange; a paired device must present the pinned certificate,
//! which is compared byte for byte.
//!
//! Core stays free of GTK imports.

use std::io::{Read, Write};
use std::net::{SocketAddr, TcpStream};
use std::pin::Pin;
use std::time::Duration;

use openssl::ssl::{Ssl, SslAcceptor, SslConnector, SslMethod, SslStream, SslVerifyMode};
use openssl::x509::X509;

use crate::core::kdeconnect::cert::Certificate;
use crate::core::kdeconnect::identity::{Identity, PACKET_TYPE_IDENTITY, PROTOCOL_VERSION, Packet};

/// How long a connecting or handshaking socket may take.
const HANDSHAKE_TIMEOUT: Duration = Duration::from_secs(10);
/// How long to wait for the next packet after the handshake.
const PACKET_TIMEOUT: Duration = Duration::from_secs(15);
/// An identity packet is small; KDE refuses anything above 8 KiB.
const MAX_IDENTITY_SIZE: usize = 8192;
/// Upper bound for a control packet line.
const MAX_PACKET_SIZE: usize = 32 * 1024 * 1024;

/// What a read returned.
pub enum Received {
    Packet(Packet),
    /// The read timed out; nothing arrived yet.
    Timeout,
    /// The other side closed the connection.
    Closed,
}

/// One established, encrypted connection.
pub struct Connection {
    stream: SslStream<TcpStream>,
    pending: Vec<u8>,
    peer: Identity,
    peer_certificate: X509,
}

impl Connection {
    pub fn peer(&self) -> &Identity {
        &self.peer
    }

    pub fn peer_certificate(&self) -> &X509 {
        &self.peer_certificate
    }

    pub fn peer_address(&self) -> Option<SocketAddr> {
        self.stream.get_ref().peer_addr().ok()
    }

    pub fn set_read_timeout(&self, timeout: Duration) {
        let _ = self.stream.get_ref().set_read_timeout(Some(timeout));
    }

    pub fn send(&mut self, packet: &Packet) -> Result<(), String> {
        self.stream
            .write_all(&packet.to_bytes())
            .and_then(|()| self.stream.flush())
            .map_err(|error| error.to_string())
    }

    /// Read one packet. A packet split across reads is kept in `pending`.
    pub fn receive(&mut self) -> Result<Received, String> {
        loop {
            if let Some(position) = self.pending.iter().position(|byte| *byte == b'\n') {
                let line: Vec<u8> = self.pending.drain(..=position).collect();
                return Packet::parse(&line[..line.len() - 1])
                    .map(Received::Packet)
                    .ok_or_else(|| "the peer sent an invalid packet".to_owned());
            }

            if self.pending.len() > MAX_PACKET_SIZE {
                return Err("the peer sent a packet that is too large".to_owned());
            }

            let mut chunk = [0u8; 4096];
            match self.stream.read(&mut chunk) {
                Ok(0) => return Ok(Received::Closed),
                Ok(read) => self.pending.extend_from_slice(&chunk[..read]),
                Err(error)
                    if error.kind() == std::io::ErrorKind::WouldBlock
                        || error.kind() == std::io::ErrorKind::TimedOut =>
                {
                    return Ok(Received::Timeout);
                }
                Err(error) => return Err(error.to_string()),
            }
        }
    }
}

/// Open a TCP socket to a discovered phone and complete the link handshake as
/// the TLS server. `expected_peer` is the pinned certificate of a paired
/// device; `None` allows pairing with a new one.
pub fn connect_as_initiator(
    address: SocketAddr,
    identity: &Identity,
    target_id: &str,
    target_protocol: i32,
    certificate: &Certificate,
    expected_peer: Option<&X509>,
) -> Result<Connection, String> {
    let tcp = TcpStream::connect_timeout(&address, HANDSHAKE_TIMEOUT)
        .map_err(|error| format!("connect to {address}: {error}"))?;
    configure(&tcp)?;

    let connection_packet = identity.connection_packet(target_id, target_protocol);
    (&tcp)
        .write_all(&connection_packet.to_bytes())
        .and_then(|()| (&tcp).flush())
        .map_err(|error| format!("send the connection packet: {error}"))?;

    let mut acceptor = SslAcceptor::mozilla_intermediate_v5(SslMethod::tls())
        .map_err(|error| error.to_string())?;
    acceptor
        .set_certificate(certificate.x509())
        .and_then(|()| acceptor.set_private_key(certificate.key()))
        .and_then(|()| acceptor.check_private_key())
        .map_err(|error| error.to_string())?;
    // Ask for the phone's certificate without letting OpenSSL reject the
    // self-signed one; the pinned certificate is checked below.
    acceptor.set_verify_callback(SslVerifyMode::PEER, |_, _| true);
    let acceptor = acceptor.build();

    let ssl = Ssl::new(acceptor.context()).map_err(|error| error.to_string())?;
    let mut stream = SslStream::new(ssl, tcp).map_err(|error| error.to_string())?;
    Pin::new(&mut stream)
        .accept()
        .map_err(|error| format!("TLS handshake: {error}"))?;

    finish(stream, identity, target_id, expected_peer)
}

/// Accept the TLS connection the phone opens for a file payload.
///
/// A payload has no identity packet: after the `kdeconnect.share.request`
/// line, the receiver dials the announced port and starts TLS. Like KDE's
/// `CompositeUploadJob`, we are the TLS server here. The peer must present the
/// certificate pinned during pairing.
pub fn accept_payload(
    tcp: TcpStream,
    certificate: &Certificate,
    expected_peer: &X509,
) -> Result<SslStream<TcpStream>, String> {
    configure(&tcp)?;

    let mut acceptor = SslAcceptor::mozilla_intermediate_v5(SslMethod::tls())
        .map_err(|error| error.to_string())?;
    acceptor
        .set_certificate(certificate.x509())
        .and_then(|()| acceptor.set_private_key(certificate.key()))
        .and_then(|()| acceptor.check_private_key())
        .map_err(|error| error.to_string())?;
    // The peer certificate is pinned manually below.
    acceptor.set_verify_callback(SslVerifyMode::PEER, |_, _| true);
    let acceptor = acceptor.build();

    let ssl = Ssl::new(acceptor.context()).map_err(|error| error.to_string())?;
    let mut stream = SslStream::new(ssl, tcp).map_err(|error| error.to_string())?;
    Pin::new(&mut stream)
        .accept()
        .map_err(|error| format!("TLS handshake: {error}"))?;

    let peer = stream
        .ssl()
        .peer_certificate()
        .ok_or_else(|| "the phone sent no certificate".to_owned())?;
    let expected = expected_peer.to_der().map_err(|error| error.to_string())?;
    let actual = peer.to_der().map_err(|error| error.to_string())?;
    if expected != actual {
        return Err("the phone presented a different certificate".to_owned());
    }

    Ok(stream)
}

/// Download a payload the phone announced (`kdeconnect.notification` icons).
///
/// The sender listens and the receiver dials, the opposite role from
/// [`accept_payload`]. The certificate pinned during pairing is checked
/// before the bytes are returned.
pub fn connect_payload(
    address: SocketAddr,
    certificate: &Certificate,
    expected_peer: &X509,
    port: u16,
    size: usize,
) -> Result<Vec<u8>, String> {
    let target = SocketAddr::new(address.ip(), port);
    // An icon is small and optional; do not let a silent phone stall the
    // packet loop for the general handshake timeout.
    let timeout = Duration::from_secs(3);
    let tcp = TcpStream::connect_timeout(&target, timeout)
        .map_err(|error| format!("connect to the payload: {error}"))?;
    configure(&tcp)?;
    let _ = tcp.set_read_timeout(Some(timeout));
    let _ = tcp.set_write_timeout(Some(timeout));

    let mut connector =
        SslConnector::builder(SslMethod::tls()).map_err(|error| error.to_string())?;
    connector
        .set_certificate(certificate.x509())
        .and_then(|()| connector.set_private_key(certificate.key()))
        .and_then(|()| connector.check_private_key())
        .map_err(|error| error.to_string())?;
    connector.set_verify(SslVerifyMode::NONE);
    let connector = connector.build();

    let ssl = Ssl::new(connector.context()).map_err(|error| error.to_string())?;
    let mut stream = SslStream::new(ssl, tcp).map_err(|error| error.to_string())?;
    Pin::new(&mut stream)
        .connect()
        .map_err(|error| format!("TLS handshake: {error}"))?;

    let peer = stream
        .ssl()
        .peer_certificate()
        .ok_or_else(|| "the phone sent no certificate".to_owned())?;
    let expected = expected_peer.to_der().map_err(|error| error.to_string())?;
    let actual = peer.to_der().map_err(|error| error.to_string())?;
    if expected != actual {
        return Err("the phone presented a different certificate".to_owned());
    }

    let mut data = vec![0u8; size];
    stream
        .read_exact(&mut data)
        .map_err(|error| format!("read the payload: {error}"))?;
    Ok(data)
}

/// Read the unencrypted connection packet from a phone that connected to us,
/// then complete the handshake as the TLS client. `trusted_certificate` looks
/// up the pinned certificate for a paired device.
pub fn accept_as_responder(
    tcp: TcpStream,
    identity: &Identity,
    certificate: &Certificate,
    trusted_certificate: impl Fn(&str) -> Option<X509>,
) -> Result<Connection, String> {
    configure(&tcp)?;

    let mut plain = &tcp;
    let line = read_line(&mut plain, MAX_IDENTITY_SIZE)?;
    let packet = Packet::parse(&line).ok_or_else(|| "invalid connection packet".to_owned())?;
    if packet.kind != PACKET_TYPE_IDENTITY {
        return Err("the peer did not send an identity packet".to_owned());
    }

    let device_id = packet
        .body_str("deviceId")
        .filter(|id| !id.is_empty())
        .ok_or_else(|| "the connection packet has no device ID".to_owned())?
        .to_owned();
    let protocol = packet.body_i64("protocolVersion").unwrap_or(0);
    if protocol < i64::from(PROTOCOL_VERSION) {
        return Err(format!(
            "the peer uses protocol {protocol}; Taoot needs {PROTOCOL_VERSION}"
        ));
    }

    if let Some(target) = packet.body_str("targetDeviceId")
        && target != identity.device_id
    {
        return Err("the connection request names another device".to_owned());
    }
    if let Some(target) = packet.body_i64("targetProtocolVersion")
        && target != i64::from(PROTOCOL_VERSION)
    {
        return Err(format!("the peer asks for protocol {target}"));
    }

    let expected = trusted_certificate(&device_id);

    let mut connector =
        SslConnector::builder(SslMethod::tls()).map_err(|error| error.to_string())?;
    connector
        .set_certificate(certificate.x509())
        .and_then(|()| connector.set_private_key(certificate.key()))
        .and_then(|()| connector.check_private_key())
        .map_err(|error| error.to_string())?;
    // The peer certificate is pinned manually below.
    connector.set_verify(SslVerifyMode::NONE);
    let connector = connector.build();

    let ssl = Ssl::new(connector.context()).map_err(|error| error.to_string())?;
    let mut stream = SslStream::new(ssl, tcp).map_err(|error| error.to_string())?;
    Pin::new(&mut stream)
        .connect()
        .map_err(|error| format!("TLS handshake: {error}"))?;

    finish(stream, identity, &device_id, expected.as_ref())
}

/// Exchange the encrypted identity packets and check the peer certificate.
fn finish(
    mut stream: SslStream<TcpStream>,
    identity: &Identity,
    target_id: &str,
    expected_peer: Option<&X509>,
) -> Result<Connection, String> {
    let peer_certificate = stream
        .ssl()
        .peer_certificate()
        .ok_or_else(|| "the peer sent no certificate".to_owned())?;

    if let Some(expected) = expected_peer {
        let expected = expected.to_der().map_err(|error| error.to_string())?;
        let actual = peer_certificate
            .to_der()
            .map_err(|error| error.to_string())?;
        if expected != actual {
            return Err("the phone presented a different certificate".to_owned());
        }
    }

    stream
        .write_all(&identity.identity_packet().to_bytes())
        .and_then(|()| stream.flush())
        .map_err(|error| format!("send our identity: {error}"))?;

    let line = read_line(&mut stream, MAX_IDENTITY_SIZE)?;
    let packet = Packet::parse(&line).ok_or_else(|| "invalid identity packet".to_owned())?;
    let peer = Identity::from_packet(&packet)
        .ok_or_else(|| "the peer sent no valid identity".to_owned())?;
    if peer.device_id != target_id {
        return Err("the phone answered with another device ID".to_owned());
    }
    if peer.protocol_version < PROTOCOL_VERSION {
        return Err(format!(
            "the phone uses protocol {}; Taoot needs {PROTOCOL_VERSION}",
            peer.protocol_version
        ));
    }

    stream
        .get_ref()
        .set_read_timeout(Some(PACKET_TIMEOUT))
        .map_err(|error| error.to_string())?;

    Ok(Connection {
        stream,
        pending: Vec::new(),
        peer,
        peer_certificate,
    })
}

fn configure(tcp: &TcpStream) -> Result<(), String> {
    tcp.set_nodelay(true).map_err(|error| error.to_string())?;
    tcp.set_read_timeout(Some(HANDSHAKE_TIMEOUT))
        .and_then(|()| tcp.set_write_timeout(Some(HANDSHAKE_TIMEOUT)))
        .map_err(|error| error.to_string())
}

/// Read one newline-terminated line without reading past it: the TLS session
/// needs every remaining byte.
fn read_line(stream: &mut impl Read, limit: usize) -> Result<Vec<u8>, String> {
    let mut line = Vec::new();
    let mut byte = [0u8; 1];

    loop {
        match stream.read(&mut byte) {
            Ok(0) => return Err("the peer closed the connection".to_owned()),
            Ok(_) => {
                if byte[0] == b'\n' {
                    return Ok(line);
                }
                line.push(byte[0]);
                if line.len() > limit {
                    return Err("the peer sent a packet that is too large".to_owned());
                }
            }
            Err(error) => return Err(error.to_string()),
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::net::TcpListener;
    use std::thread;

    fn identity(tag: char) -> Identity {
        Identity::new(tag.to_string().repeat(32), format!("{tag} device"))
    }

    fn certificate(tag: char) -> Certificate {
        Certificate::generate(&tag.to_string().repeat(32)).expect("certificate")
    }

    #[test]
    fn the_loopback_handshake_exchanges_identities() {
        let listener = TcpListener::bind(("127.0.0.1", 0)).expect("listen");
        let address = listener.local_addr().expect("address");

        let ours = identity('a');
        let theirs = identity('b');
        let our_cert = certificate('a');
        let their_cert = certificate('b');

        let target_id = ours.device_id.clone();
        let server = thread::spawn(move || {
            let (tcp, _) = listener.accept().expect("accept");
            let identity = ours.clone();
            let cert = our_cert;
            accept_as_responder(tcp, &identity, &cert, |_| None)
        });

        let client = connect_as_initiator(
            address,
            &theirs,
            &target_id,
            PROTOCOL_VERSION,
            &their_cert,
            None,
        )
        .expect("connect");

        let server = server.join().expect("join").expect("accept");
        assert_eq!(client.peer().device_id, "a".repeat(32));
        assert_eq!(server.peer().device_id, theirs.device_id);
    }

    #[test]
    fn payload_accepts_the_pinned_certificate_and_carries_bytes() {
        let listener = TcpListener::bind(("127.0.0.1", 0)).expect("listen");
        let address = listener.local_addr().expect("address");

        let ours = certificate('a');
        let theirs = certificate('b');
        let expected = theirs.x509().clone();

        let server = thread::spawn(move || {
            let (tcp, _) = listener.accept().expect("accept");
            let mut payload = accept_payload(tcp, &ours, &expected).expect("payload");
            let mut data = [0u8; 5];
            payload.read_exact(&mut data).expect("read");
            data
        });

        let mut connector = SslConnector::builder(SslMethod::tls()).expect("connector");
        connector
            .set_certificate(theirs.x509())
            .and_then(|()| connector.set_private_key(theirs.key()))
            .and_then(|()| connector.check_private_key())
            .expect("certificate");
        connector.set_verify(SslVerifyMode::NONE);
        let connector = connector.build();

        let tcp = TcpStream::connect(address).expect("connect");
        let mut stream = connector.connect("taoot", tcp).expect("tls");
        stream.write_all(b"hello").expect("write");
        stream.flush().expect("flush");

        assert_eq!(&server.join().expect("join"), b"hello");
    }

    #[test]
    fn payload_rejects_a_different_certificate() {
        let listener = TcpListener::bind(("127.0.0.1", 0)).expect("listen");
        let address = listener.local_addr().expect("address");

        let ours = certificate('a');
        let theirs = certificate('b');
        // The pinned certificate belongs to a third device.
        let wrong = certificate('c');
        let expected = wrong.x509().clone();

        let server = thread::spawn(move || {
            let (tcp, _) = listener.accept().expect("accept");
            accept_payload(tcp, &ours, &expected)
        });

        let mut connector = SslConnector::builder(SslMethod::tls()).expect("connector");
        connector
            .set_certificate(theirs.x509())
            .and_then(|()| connector.set_private_key(theirs.key()))
            .and_then(|()| connector.check_private_key())
            .expect("certificate");
        connector.set_verify(SslVerifyMode::NONE);
        let connector = connector.build();

        let tcp = TcpStream::connect(address).expect("connect");
        // The client may see the close before it finishes writing; either way
        // the server must reject the certificate.
        let _ = connector.connect("taoot", tcp);

        assert!(server.join().expect("join").is_err());
    }

    #[test]
    fn packets_travel_after_the_handshake() {
        let listener = TcpListener::bind(("127.0.0.1", 0)).expect("listen");
        let address = listener.local_addr().expect("address");

        let ours = identity('a');
        let theirs = identity('b');
        let our_cert = certificate('a');
        let their_cert = certificate('b');
        let target_id = ours.device_id.clone();

        let server = thread::spawn(move || {
            let (tcp, _) = listener.accept().expect("accept");
            let mut connection =
                accept_as_responder(tcp, &ours, &our_cert, |_| None).expect("accept");
            let packet = loop {
                match connection.receive().expect("receive") {
                    Received::Packet(packet) => break packet,
                    Received::Timeout => continue,
                    Received::Closed => panic!("closed"),
                }
            };
            connection
                .send(&Packet::new("kdeconnect.ping", serde_json::json!({})))
                .expect("send");
            packet
        });

        let mut client = connect_as_initiator(
            address,
            &theirs,
            &target_id,
            PROTOCOL_VERSION,
            &their_cert,
            None,
        )
        .expect("connect");

        client
            .send(&Packet::new(
                "kdeconnect.pair",
                serde_json::json!({"pair": true}),
            ))
            .expect("send");

        let received = loop {
            match client.receive().expect("receive") {
                Received::Packet(packet) => break packet,
                Received::Timeout => continue,
                Received::Closed => panic!("closed"),
            }
        };

        let sent = server.join().expect("join");
        assert_eq!(sent.kind, "kdeconnect.pair");
        assert_eq!(received.kind, "kdeconnect.ping");
    }

    #[test]
    fn a_changed_certificate_is_refused() {
        let listener = TcpListener::bind(("127.0.0.1", 0)).expect("listen");
        let address = listener.local_addr().expect("address");

        let ours = identity('a');
        let theirs = identity('b');
        let our_cert = certificate('a');
        let their_cert = certificate('b');
        let another_cert = certificate('c');
        let target_id = ours.device_id.clone();

        let server = thread::spawn(move || {
            let (tcp, _) = listener.accept().expect("accept");
            accept_as_responder(tcp, &ours, &our_cert, move |_| {
                Some(another_cert.x509().to_owned())
            })
        });

        // The initiator may finish its side; the responder must reject it.
        let _ = connect_as_initiator(
            address,
            &theirs,
            &target_id,
            PROTOCOL_VERSION,
            &their_cert,
            None,
        );

        let responder = server.join().expect("join");
        assert!(responder.is_err());
    }
}
