// SPDX-License-Identifier: GPL-3.0-or-later

//! Device discovery through `adb track-devices -l`.
//!
//! adb streams the complete device list as length-prefixed frames: four ASCII
//! hex digits holding the payload length, then the payload. An empty payload
//! means "no devices". With `-l` each line is
//! `serial<TAB>state key:value key:value…`; the padding between the serial and
//! the state is not guaranteed, so the parser splits on any whitespace run.
//!
//! This module has no GTK imports: the UI owns the channel and renders plain
//! [`Device`] values.

use std::fmt;
use std::io::{self, BufRead, BufReader, Read};
use std::process::{Child, Command, Stdio};
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::{Arc, Mutex};
use std::thread;
use std::time::Duration;

use async_channel::Sender;

use crate::core::toolchain::Toolchain;

/// How long to wait before restarting `track-devices` after it ends, for
/// example because another adb server replaced ours.
const RESTART_DELAY: Duration = Duration::from_secs(2);

#[derive(Clone, Debug, PartialEq, Eq)]
pub enum DeviceState {
    Ready,
    Unauthorized,
    Offline,
    Other(String),
}

impl DeviceState {
    fn from_adb(raw: &str) -> Self {
        match raw {
            "device" => Self::Ready,
            "unauthorized" => Self::Unauthorized,
            "offline" => Self::Offline,
            other => Self::Other(other.to_owned()),
        }
    }

    pub fn is_ready(&self) -> bool {
        matches!(self, Self::Ready)
    }
}

impl fmt::Display for DeviceState {
    /// The raw adb word, so log entries match what adb printed. The UI
    /// translates it.
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Self::Ready => f.write_str("device"),
            Self::Unauthorized => f.write_str("unauthorized"),
            Self::Offline => f.write_str("offline"),
            Self::Other(raw) => f.write_str(raw),
        }
    }
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Device {
    pub serial: String,
    pub state: DeviceState,
    pub model: Option<String>,
    pub product: Option<String>,
    pub device: Option<String>,
    pub usb: Option<String>,
    pub transport_id: Option<String>,
}

impl Device {
    /// Human name: the model (or device code) with adb's underscores turned
    /// into spaces, falling back to the serial.
    pub fn name(&self) -> String {
        self.model
            .as_deref()
            .or(self.device.as_deref())
            .map(|value| value.replace('_', " "))
            .unwrap_or_else(|| self.serial.clone())
    }

    pub fn is_usb(&self) -> bool {
        self.usb.is_some()
    }
}

/// One frame of `track-devices` output.
pub fn parse_frame(payload: &str) -> Vec<Device> {
    payload
        .lines()
        .filter(|line| !line.trim().is_empty())
        .map(parse_line)
        .collect()
}

fn parse_line(line: &str) -> Device {
    let mut fields = line.split_whitespace();

    let serial = fields.next().unwrap_or_default().to_owned();
    let state = DeviceState::from_adb(fields.next().unwrap_or_default());

    let mut device = Device {
        serial,
        state,
        model: None,
        product: None,
        device: None,
        usb: None,
        transport_id: None,
    };

    for field in fields {
        let Some((key, value)) = field.split_once(':') else {
            continue;
        };

        let slot = match key {
            "model" => &mut device.model,
            "product" => &mut device.product,
            "device" => &mut device.device,
            "usb" => &mut device.usb,
            "transport_id" => &mut device.transport_id,
            _ => continue,
        };
        *slot = Some(value.to_owned());
    }

    device
}

#[derive(Clone, Debug)]
pub enum DeviceEvent {
    Listed(Vec<Device>),
    Failed(String),
}

/// Runs `adb track-devices -l` for as long as the returned handle lives.
pub struct Monitor {
    stop: Arc<AtomicBool>,
    child: Arc<Mutex<Option<Child>>>,
}

impl Monitor {
    pub fn stop(&self) {
        self.stop.store(true, Ordering::Relaxed);
        if let Some(child) = self.child.lock().expect("child slot").as_mut() {
            let _ = child.kill();
        }
    }
}

impl Drop for Monitor {
    fn drop(&mut self) {
        self.stop();
    }
}

pub fn watch(toolchain: Toolchain, sender: Sender<DeviceEvent>) -> Monitor {
    let stop = Arc::new(AtomicBool::new(false));
    let child = Arc::new(Mutex::new(None));

    let monitor = Monitor {
        stop: Arc::clone(&stop),
        child: Arc::clone(&child),
    };

    thread::spawn(move || {
        let mut last: Option<Vec<Device>> = None;
        let mut last_error: Option<String> = None;

        loop {
            if stop.load(Ordering::Relaxed) || sender.is_closed() {
                break;
            }

            let outcome = stream(&toolchain, &child, &sender, &mut last);

            // The next `track-devices` process starts from scratch, so the
            // current list must be sent again even if it is unchanged.
            // Otherwise a recovered device would leave the window on the
            // "discovery failed" page.
            last = None;

            if stop.load(Ordering::Relaxed) || sender.is_closed() {
                break;
            }

            if let Err(message) = outcome {
                // Do not repeat the same failure on every retry.
                if last_error.as_deref() != Some(message.as_str()) {
                    last_error = Some(message.clone());
                    let _ = sender.send_blocking(DeviceEvent::Failed(message));
                }
            }

            thread::sleep(RESTART_DELAY);
        }
    });

    monitor
}

fn stream(
    toolchain: &Toolchain,
    child_slot: &Mutex<Option<Child>>,
    sender: &Sender<DeviceEvent>,
    last: &mut Option<Vec<Device>>,
) -> Result<(), String> {
    let mut command = Command::new(&toolchain.adb);
    command
        .arg("track-devices")
        .arg("-l")
        .stdin(Stdio::null())
        .stdout(Stdio::piped())
        .stderr(Stdio::piped());
    toolchain.configure(&mut command);

    let mut child = command
        .spawn()
        .map_err(|err| format!("{}: {err}", toolchain.adb.display()))?;

    let Some(stdout) = child.stdout.take() else {
        return Err("adb track-devices: stdout is not piped".to_owned());
    };
    let Some(stderr) = child.stderr.take() else {
        return Err("adb track-devices: stderr is not piped".to_owned());
    };

    *child_slot.lock().expect("child slot") = Some(child);

    // Drain stderr in parallel so a chatty adb cannot fill the pipe and block.
    let stderr_reader = thread::spawn(move || {
        let mut text = String::new();
        let _ = BufReader::new(stderr).read_to_string(&mut text);
        text
    });

    let mut reader = BufReader::new(stdout);
    let outcome = loop {
        match read_frame(&mut reader) {
            Ok(Some(payload)) => {
                let devices = parse_frame(&payload);
                if last.as_ref() != Some(&devices) {
                    *last = Some(devices.clone());
                    if sender.send_blocking(DeviceEvent::Listed(devices)).is_err() {
                        break Ok(());
                    }
                }
            }
            Ok(None) => break Ok(()),
            Err(err) => break Err(format!("adb track-devices: {err}")),
        }
    };

    let status = child_slot
        .lock()
        .expect("child slot")
        .take()
        .and_then(|mut child| child.wait().ok());
    let stderr = stderr_reader.join().unwrap_or_default();

    outcome?;

    let status = status
        .map(|status| status.to_string())
        .unwrap_or_else(|| "unknown status".to_owned());
    let detail = stderr.trim();

    if detail.is_empty() {
        Err(format!("adb track-devices stopped ({status})"))
    } else {
        Err(format!("adb track-devices stopped ({status}): {detail}"))
    }
}

fn read_frame(reader: &mut impl BufRead) -> io::Result<Option<String>> {
    let mut header = [0u8; 4];
    match reader.read_exact(&mut header) {
        Ok(()) => {}
        Err(err) if err.kind() == io::ErrorKind::UnexpectedEof => return Ok(None),
        Err(err) => return Err(err),
    }

    let text = std::str::from_utf8(&header)
        .map_err(|_| io::Error::new(io::ErrorKind::InvalidData, "non-hex frame header"))?;
    let len = usize::from_str_radix(text, 16).map_err(|_| {
        io::Error::new(
            io::ErrorKind::InvalidData,
            format!("invalid frame length {text:?}"),
        )
    })?;

    let mut payload = vec![0u8; len];
    reader.read_exact(&mut payload)?;

    Ok(Some(String::from_utf8_lossy(&payload).into_owned()))
}

#[cfg(test)]
mod tests {
    use super::*;

    // Shaped like `adb track-devices -l` output for one USB phone; the
    // serial and model are placeholders.
    const REAL_FRAME: &str = "ABC123DEF456       device usb:1-3 product:EXAMPLE-OP \
                              model:Example_Phone device:Example-Phone transport_id:1\n";

    #[test]
    fn parses_a_listed_device() {
        let devices = parse_frame(REAL_FRAME);

        assert_eq!(devices.len(), 1);
        let device = &devices[0];
        assert_eq!(device.serial, "ABC123DEF456");
        assert_eq!(device.state, DeviceState::Ready);
        assert_eq!(device.model.as_deref(), Some("Example_Phone"));
        assert_eq!(device.product.as_deref(), Some("EXAMPLE-OP"));
        assert_eq!(device.usb.as_deref(), Some("1-3"));
        assert_eq!(device.transport_id.as_deref(), Some("1"));
        assert_eq!(device.name(), "Example Phone");
        assert!(device.is_usb());
    }

    #[test]
    fn empty_frame_means_no_devices() {
        assert!(parse_frame("").is_empty());
        assert!(parse_frame("\n").is_empty());
    }

    #[test]
    fn keeps_unknown_states_verbatim() {
        let devices = parse_frame("emulator-5554\toffline\nR58M123\tunauthorized\n");

        assert_eq!(devices[0].state, DeviceState::Offline);
        assert_eq!(devices[1].state, DeviceState::Unauthorized);
        assert!(!devices[1].is_usb());
    }

    #[test]
    fn name_falls_back_to_serial() {
        let devices = parse_frame("ABC123\tdevice\n");

        assert_eq!(devices[0].name(), "ABC123");
    }

    #[test]
    fn reads_length_prefixed_frames() {
        let payload = "ABC123\tdevice\n";
        let input = format!("{:04x}{payload}0000", payload.len());
        let mut reader = BufReader::new(input.as_bytes());

        assert_eq!(read_frame(&mut reader).unwrap().as_deref(), Some(payload));
        assert_eq!(read_frame(&mut reader).unwrap().as_deref(), Some(""));
        assert_eq!(read_frame(&mut reader).unwrap(), None);
    }
}
