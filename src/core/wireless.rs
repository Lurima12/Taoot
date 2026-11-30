// SPDX-License-Identifier: GPL-3.0-or-later

//! Wireless ADB helpers (M6).
//!
//! Commands are argument vectors, never shell strings. The pairing code is
//! passed as an argument and is never logged, returned in an error, or saved.

// The UI wires these in the next M6 slice; keep clippy green until then.
#![allow(dead_code)]

use std::process::{Command, Stdio};

use crate::core::device_info::parse_ip_address;
use crate::core::toolchain::Toolchain;

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum ServiceKind {
    Pairing,
    Connect,
    Other,
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct MdnsService {
    pub name: String,
    pub kind: ServiceKind,
    pub address: String,
}

pub fn mdns_services(toolchain: &Toolchain) -> Result<Vec<MdnsService>, String> {
    let output = run(toolchain, &["mdns", "services"])?;
    Ok(parse_mdns(&output))
}

/// `adb pair HOST[:PORT] CODE`. The code is deliberately not included in any
/// error message (C6).
pub fn pair(toolchain: &Toolchain, address: &str, code: &str) -> Result<String, String> {
    if code.trim().is_empty() {
        return Err("The pairing code is empty".to_owned());
    }
    run(toolchain, &["pair", address, code])
}

pub fn connect(toolchain: &Toolchain, address: &str) -> Result<String, String> {
    run(toolchain, &["connect", address])
}

pub fn disconnect(toolchain: &Toolchain, address: &str) -> Result<String, String> {
    run(toolchain, &["disconnect", address])
}

/// Switch a USB device to TCP/IP mode; the caller then connects to its IP.
pub fn enable_tcpip(toolchain: &Toolchain, serial: &str, port: u16) -> Result<String, String> {
    let port = port.to_string();
    run(toolchain, &["-s", serial, "tcpip", &port])
}

pub fn device_ip(toolchain: &Toolchain, serial: &str) -> Option<String> {
    let output = run(toolchain, &["-s", serial, "shell", "ip", "-4", "addr"]).ok()?;
    parse_ip_address(&output)
}

/// Parse `adb mdns services`:
/// `name<TAB>_adb-tls-pairing._tcp.<TAB>192.0.2.42:37099`.
pub fn parse_mdns(output: &str) -> Vec<MdnsService> {
    output
        .lines()
        .map(str::trim)
        .filter(|line| !line.is_empty() && !line.starts_with("List of discovered"))
        .filter_map(|line| {
            let mut fields = line.split_whitespace();
            let name = fields.next()?;
            let service = fields.next()?;
            let address = fields.next()?;

            let kind = if service.starts_with("_adb-tls-pairing") {
                ServiceKind::Pairing
            } else if service.starts_with("_adb-tls-connect") {
                ServiceKind::Connect
            } else {
                ServiceKind::Other
            };

            Some(MdnsService {
                name: name.to_owned(),
                kind,
                address: address.to_owned(),
            })
        })
        .collect()
}

fn run(toolchain: &Toolchain, args: &[&str]) -> Result<String, String> {
    let mut command = Command::new(&toolchain.adb);
    command
        .args(args)
        .stdin(Stdio::null())
        .stdout(Stdio::piped())
        .stderr(Stdio::piped());
    toolchain.configure(&mut command);

    let output = command
        .output()
        .map_err(|err| format!("{}: {err}", toolchain.adb.display()))?;
    let stdout = String::from_utf8_lossy(&output.stdout).trim().to_owned();
    let stderr = String::from_utf8_lossy(&output.stderr).trim().to_owned();

    if output.status.success() {
        Ok(if stdout.is_empty() { stderr } else { stdout })
    } else if stderr.is_empty() {
        Err(format!("adb exited with {}", output.status))
    } else {
        Err(stderr)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn parses_pairing_and_connect_services() {
        let output = "\
List of discovered mdns services
adb-ABC123-XYZ	_adb-tls-pairing._tcp	192.0.2.42:37099
adb-ABC123-QWE	_adb-tls-connect._tcp	192.0.2.42:5555
";

        let services = parse_mdns(output);
        assert_eq!(services.len(), 2);
        assert_eq!(services[0].kind, ServiceKind::Pairing);
        assert_eq!(services[0].address, "192.0.2.42:37099");
        assert_eq!(services[1].kind, ServiceKind::Connect);
        assert_eq!(services[1].address, "192.0.2.42:5555");
    }

    #[test]
    fn ignores_the_header_and_unknown_services() {
        let output = "\
List of discovered mdns services
something _http._tcp 192.0.2.42:8080
";

        let services = parse_mdns(output);
        assert_eq!(services.len(), 1);
        assert_eq!(services[0].kind, ServiceKind::Other);
    }

    #[test]
    fn rejects_an_empty_pairing_code() {
        let toolchain = Toolchain {
            scrcpy: std::path::PathBuf::from("scrcpy"),
            adb: std::path::PathBuf::from("adb"),
            server: std::path::PathBuf::from("scrcpy-server"),
        };

        assert!(pair(&toolchain, "192.0.2.42:37099", "  ").is_err());
    }
}
