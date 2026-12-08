// SPDX-License-Identifier: GPL-3.0-or-later

//! Send files to the phone over the companion link (KDE Connect share).
//!
//! Wire facts come from `kdeconnect-kde` (`core/backends/lan/uploadjob.cpp`,
//! `compositeuploadjob.cpp`) and `kdeconnect-android`
//! (`plugins/share/SharePlugin.kt`):
//!
//! * the sender listens on TCP 1739-1764 and sends one
//!   `kdeconnect.share.request` per file with `filename`, `payloadSize`,
//!   `numberOfFiles`, `totalPayloadSize` and `payloadTransferInfo: {port}`;
//! * the phone dials that port and speaks TLS to the sender, then reads
//!   exactly `payloadSize` bytes. The pinned certificate is checked before
//!   any file content is written;
//! * a file with no bytes is announced without a payload, and the phone
//!   creates it empty.
//!
//! The phone chooses where the file lands (its share plugin uses Downloads);
//! Tumbu cannot pick a folder over this plugin. Core stays free of GTK.

use std::fs::File;
use std::io::{Read, Write};
use std::net::{TcpListener, TcpStream};
use std::path::Path;
use std::time::{Duration, Instant, SystemTime, UNIX_EPOCH};

use async_channel::Sender;
use openssl::x509::X509;
use serde_json::{Value, json};

use crate::core::kdeconnect::cert::Certificate;
use crate::core::kdeconnect::identity::Packet;
use crate::core::kdeconnect::plugins::PACKET_TYPE_SHARE_REQUEST;
use crate::core::kdeconnect::transport;

/// KDE's payload port range (`CompositeUploadJob::MIN_PORT`/`MAX_PORT`).
pub const PAYLOAD_PORT_MIN: u16 = 1739;
pub const PAYLOAD_PORT_MAX: u16 = 1764;
/// How long the phone may take to open the payload connection.
const CONNECT_TIMEOUT: Duration = Duration::from_secs(30);
/// Socket timeout for the payload itself.
const TRANSFER_TIMEOUT: Duration = Duration::from_secs(60);
const CHUNK: usize = 64 * 1024;

/// What the UI hears while files are sent. `index` is zero-based, `count` is
/// the number of files the batch was started with.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum ShareUpdate {
    Started {
        index: usize,
        count: usize,
        file: String,
        total: u64,
    },
    Progress {
        index: usize,
        file: String,
        sent: u64,
        total: u64,
    },
    Sent {
        index: usize,
        file: String,
    },
    Failed {
        index: usize,
        file: String,
        message: String,
    },
    Finished {
        sent: usize,
        failed: usize,
    },
}

/// Send the whole batch, one file at a time. `send` hands a packet to the
/// established link; it returns false when that link is gone.
pub fn run(
    certificate: &Certificate,
    expected_peer: X509,
    paths: &[std::path::PathBuf],
    updates: &Sender<ShareUpdate>,
    send: impl Fn(Packet) -> bool,
) {
    let count = paths.len();
    let mut sent = 0;
    let mut failed = 0;

    for (index, path) in paths.iter().enumerate() {
        let file = display_name(path);
        let total = std::fs::metadata(path).map(|meta| meta.len()).unwrap_or(0);
        let _ = updates.send_blocking(ShareUpdate::Started {
            index,
            count,
            file: file.clone(),
            total,
        });

        match send_one(
            certificate,
            &expected_peer,
            path,
            index,
            &file,
            total,
            updates,
            &send,
        ) {
            Ok(()) => {
                sent += 1;
                let _ = updates.send_blocking(ShareUpdate::Sent {
                    index,
                    file: file.clone(),
                });
            }
            Err(message) => {
                failed += 1;
                let _ = updates.send_blocking(ShareUpdate::Failed {
                    index,
                    file: file.clone(),
                    message,
                });
                // KDE's composite job stops at the first failure; do the same
                // instead of hammering a link that just broke.
                break;
            }
        }
    }

    let _ = updates.send_blocking(ShareUpdate::Finished { sent, failed });
}

#[allow(clippy::too_many_arguments)]
fn send_one(
    certificate: &Certificate,
    expected_peer: &X509,
    path: &Path,
    index: usize,
    file: &str,
    total: u64,
    updates: &Sender<ShareUpdate>,
    send: &impl Fn(Packet) -> bool,
) -> Result<(), String> {
    let modified = modified_millis(path);
    let (listener, port) = if total == 0 {
        (None, None)
    } else {
        let (listener, port) = listen()?;
        (Some(listener), Some(port))
    };

    let packet_body = request_body(file, total, modified);
    let mut packet = Packet::new(PACKET_TYPE_SHARE_REQUEST, packet_body);
    if let Some(port) = port {
        packet.payload_size = Some(total as i64);
        packet.payload_transfer_info = Some(json!({ "port": port }));
    }
    if !send(packet) {
        return Err("The companion link closed before the file was announced.".to_owned());
    }

    let Some(listener) = listener else {
        return Ok(());
    };

    let tcp = accept_with_timeout(&listener)?;
    let mut stream = transport::accept_payload(tcp, certificate, expected_peer)
        .map_err(|error| format!("The phone could not open the transfer: {error}"))?;
    let _ = stream.get_ref().set_read_timeout(Some(TRANSFER_TIMEOUT));
    let _ = stream.get_ref().set_write_timeout(Some(TRANSFER_TIMEOUT));

    let mut source = File::open(path).map_err(|error| format!("Cannot read the file: {error}"))?;
    let mut buffer = vec![0u8; CHUNK];
    let mut sent: u64 = 0;
    let mut last_report = Instant::now();

    loop {
        let read = source
            .read(&mut buffer)
            .map_err(|error| format!("Cannot read the file: {error}"))?;
        if read == 0 {
            break;
        }
        stream
            .write_all(&buffer[..read])
            .map_err(|error| format!("The phone closed the transfer: {error}"))?;
        sent = sent.saturating_add(read as u64);
        if last_report.elapsed() >= Duration::from_millis(120) || sent >= total {
            last_report = Instant::now();
            let _ = updates.send_blocking(ShareUpdate::Progress {
                index,
                file: file.to_owned(),
                sent,
                total,
            });
        }
    }

    stream
        .flush()
        .map_err(|error| format!("The phone closed the transfer: {error}"))?;
    // The phone closes its side after reading payloadSize bytes; a failed
    // shutdown must not turn a delivered file into an error.
    let _ = stream.shutdown();
    Ok(())
}

/// Bind the first free port in KDE's payload range.
fn listen() -> Result<(TcpListener, u16), String> {
    for port in PAYLOAD_PORT_MIN..=PAYLOAD_PORT_MAX {
        if let Ok(listener) = TcpListener::bind(("0.0.0.0", port)) {
            return Ok((listener, port));
        }
    }
    Err("No free port for the file transfer (1739-1764 are busy).".to_owned())
}

fn accept_with_timeout(listener: &TcpListener) -> Result<TcpStream, String> {
    listener
        .set_nonblocking(true)
        .map_err(|error| error.to_string())?;
    let deadline = Instant::now() + CONNECT_TIMEOUT;
    loop {
        match listener.accept() {
            Ok((tcp, _)) => {
                let _ = tcp.set_nonblocking(false);
                let _ = tcp.set_nodelay(true);
                return Ok(tcp);
            }
            Err(error) if error.kind() == std::io::ErrorKind::WouldBlock => {
                if Instant::now() >= deadline {
                    return Err(
                        "The phone did not open the transfer. Check that KDE Connect is connected on it."
                            .to_owned(),
                    );
                }
                std::thread::sleep(Duration::from_millis(50));
            }
            Err(error) => return Err(format!("Cannot accept the transfer: {error}")),
        }
    }
}

/// The `body` KDE's share plugin reads. The byte count lives in the packet's
/// top-level `payloadSize`, not here.
fn request_body(file: &str, total: u64, modified: Option<u64>) -> Value {
    let mut body = json!({
        "filename": file,
        "numberOfFiles": 1,
        "totalPayloadSize": total,
    });
    if let Some(modified) = modified {
        body["lastModified"] = json!(modified);
    }
    body
}

fn modified_millis(path: &Path) -> Option<u64> {
    std::fs::metadata(path)
        .and_then(|meta| meta.modified())
        .ok()
        .and_then(|time| time.duration_since(UNIX_EPOCH).ok())
        .map(|duration| duration.as_millis() as u64)
        .filter(|millis| *millis > 0)
        .or_else(|| {
            SystemTime::now()
                .duration_since(UNIX_EPOCH)
                .ok()
                .map(|duration| duration.as_millis() as u64)
        })
}

/// Only the base name goes on the wire: the phone never sees Tumbu's local
/// directories, and no path separator can be injected into its filename.
fn display_name(path: &Path) -> String {
    path.file_name()
        .and_then(|name| name.to_str())
        .filter(|name| !name.is_empty() && *name != "." && *name != "..")
        .unwrap_or("file")
        .to_owned()
}

#[cfg(test)]
mod tests {
    use super::*;
    use openssl::ssl::{SslConnector, SslMethod, SslVerifyMode};
    use std::io::Read;

    #[test]
    fn sends_a_file_to_a_tls_receiver() {
        let path =
            std::env::temp_dir().join(format!("tumbu-share-test-{}.txt", std::process::id()));
        std::fs::write(&path, b"hello from Tumbu").expect("write");
        let name = path
            .file_name()
            .and_then(|name| name.to_str())
            .unwrap()
            .to_owned();

        let ours = Certificate::generate(&"a".repeat(32)).expect("our certificate");
        let phone =
            std::sync::Arc::new(Certificate::generate(&"b".repeat(32)).expect("phone certificate"));
        let expected = phone.x509().clone();

        let receiver: std::rc::Rc<std::cell::RefCell<Option<std::thread::JoinHandle<Vec<u8>>>>> =
            std::rc::Rc::new(std::cell::RefCell::new(None));
        let receiver_for_send = std::rc::Rc::clone(&receiver);
        let phone_for_send = std::sync::Arc::clone(&phone);

        let send = move |packet: Packet| {
            let port = packet
                .payload_transfer_info
                .as_ref()
                .and_then(|info| info["port"].as_u64())
                .expect("payload port") as u16;
            assert_eq!(packet.kind, PACKET_TYPE_SHARE_REQUEST);
            assert_eq!(packet.body["filename"], name);
            assert_eq!(packet.payload_size, Some(16));

            let phone = std::sync::Arc::clone(&phone_for_send);
            let handle = std::thread::spawn(move || {
                let mut connector = SslConnector::builder(SslMethod::tls()).expect("connector");
                connector
                    .set_certificate(phone.x509())
                    .and_then(|()| connector.set_private_key(phone.key()))
                    .and_then(|()| connector.check_private_key())
                    .expect("certificate");
                connector.set_verify(SslVerifyMode::NONE);
                let connector = connector.build();
                let tcp = TcpStream::connect(("127.0.0.1", port)).expect("connect");
                let mut stream = connector.connect("tumbu", tcp).expect("tls");
                let mut data = Vec::new();
                stream.read_to_end(&mut data).expect("read");
                data
            });
            *receiver_for_send.borrow_mut() = Some(handle);
            true
        };

        let (updates, receiver_updates) = async_channel::unbounded();
        run(&ours, expected, std::slice::from_ref(&path), &updates, send);

        let _ = std::fs::remove_file(&path);

        let handle = receiver.borrow_mut().take().expect("receiver started");
        assert_eq!(handle.join().expect("join"), b"hello from Tumbu");

        let mut saw_sent = false;
        while let Ok(update) = receiver_updates.try_recv() {
            if matches!(update, ShareUpdate::Sent { .. }) {
                saw_sent = true;
            }
        }
        assert!(saw_sent);
    }

    #[test]
    fn body_announces_the_payload_port() {
        let body = request_body("holiday.jpg", 4096, Some(1_700_000_000_000));
        assert_eq!(body["filename"], "holiday.jpg");
        assert_eq!(body["numberOfFiles"], 1);
        assert_eq!(body["totalPayloadSize"], 4096);
        assert_eq!(body["lastModified"], 1_700_000_000_000u64);
        assert!(body.get("payloadSize").is_none());
    }

    #[test]
    fn empty_file_has_no_payload() {
        let body = request_body("empty.txt", 0, None);
        assert_eq!(body["filename"], "empty.txt");
        assert_eq!(body["totalPayloadSize"], 0);
        assert!(body.get("payloadSize").is_none());
    }

    #[test]
    fn only_the_base_name_crosses_the_link() {
        assert_eq!(
            display_name(Path::new("/home/person/Photos/a.jpg")),
            "a.jpg"
        );
        assert_eq!(display_name(Path::new("..")), "file");
        assert_eq!(display_name(Path::new("/")), "file");
    }
}
