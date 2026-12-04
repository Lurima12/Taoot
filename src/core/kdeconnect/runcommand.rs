// SPDX-License-Identifier: GPL-3.0-or-later

//! Host side of KDE Connect's RunCommand plugin (CR-20).
//!
//! The paired phone lists the commands Tumbu offers and can run one; the
//! command runs here, on the computer. Packet shapes come from KDE's
//! `runcommandplugin.cpp` / `kdeconnect_runcommand.json`:
//!
//! * the phone sends `kdeconnect.runcommand.request` with either
//!   `requestCommandList: true`, `key: <id>`, `setup: true` or `stop: true`;
//! * Tumbu answers with `kdeconnect.runcommand` (`commandList` as a JSON
//!   string, `canAddCommand: true`) and `kdeconnect.runcommand.output`
//!   (`commandStarted`, `commandOutput`, `commandFinished` with an `id`).
//!
//! Offered commands are command lines. They are split into an argument vector
//! and executed without a shell (C3: never `sh -c`), so pipes, redirection
//! and variable expansion do not work. Core stays free of GTK imports.

use std::collections::HashMap;
use std::io::{BufRead, BufReader};
use std::process::{Command, Stdio};
use std::sync::atomic::{AtomicBool, AtomicU64, Ordering};
use std::sync::{Arc, Mutex};
use std::thread;
use std::time::Duration;

use serde_json::json;

use crate::core::commands::{CommandEntry, Commands};
use crate::core::kdeconnect::identity::Packet;
use crate::core::kdeconnect::plugins;
use crate::core::options::split_raw_args;

/// How often a running command is checked, so `stop` reacts quickly.
const POLL_INTERVAL: Duration = Duration::from_millis(100);

/// Sends packets back to the phone that asked. `monitor` builds it from the
/// link's own packet queue.
type Sender = Arc<dyn Fn(Packet) + Send + Sync>;

/// Runs offered commands for one phone.
#[derive(Clone)]
pub struct RunCommandHost {
    send: Sender,
    running: Arc<Mutex<HashMap<u64, Arc<AtomicBool>>>>,
    next_id: Arc<AtomicU64>,
}

impl RunCommandHost {
    pub fn new(send: Sender) -> Self {
        Self {
            send,
            running: Arc::new(Mutex::new(HashMap::new())),
            next_id: Arc::new(AtomicU64::new(1)),
        }
    }

    /// Send the `commandList`, KDE's answer to a request or to connecting.
    pub fn send_command_list(&self) {
        self.emit(command_list_packet(&Commands::load()));
    }

    /// Run the offered command the phone picked. Unknown keys are ignored, as
    /// in KDE's plugin.
    pub fn run(&self, key: &str) {
        let commands = Commands::load();
        let Some(entry) = commands.find_offered(key) else {
            return;
        };
        self.run_entry(entry);
    }

    /// Run one offered command and report it. Split out from [`Self::run`] so
    /// a test can exercise the real execution path without a phone.
    fn run_entry(&self, entry: CommandEntry) {
        let id = self.next_id.fetch_add(1, Ordering::Relaxed);
        let argv = match split_raw_args(&entry.command) {
            Ok(argv) if !argv.is_empty() => argv,
            Ok(_) => return,
            Err(error) => {
                self.output(id, None, Some(error));
                self.finish(id, false, None);
                return;
            }
        };

        self.emit(Packet::new(
            plugins::PACKET_TYPE_RUNCOMMAND_OUTPUT,
            json!({"commandStarted": true, "command": entry.command, "id": id}),
        ));

        let mut command = Command::new(&argv[0]);
        command
            .args(&argv[1..])
            .stdin(Stdio::null())
            .stdout(Stdio::piped())
            .stderr(Stdio::piped());
        let mut child = match command.spawn() {
            Ok(child) => child,
            Err(error) => {
                self.output(id, Some(format!("{error}")), None);
                self.finish(id, false, None);
                return;
            }
        };

        let stdout = child.stdout.take();
        let stderr = child.stderr.take();
        let stop = Arc::new(AtomicBool::new(false));
        if let Ok(mut running) = self.running.lock() {
            running.insert(id, Arc::clone(&stop));
        }

        let stdout_reader = read_lines(stdout, Arc::clone(&self.send), id, true);
        let stderr_reader = read_lines(stderr, Arc::clone(&self.send), id, false);

        let status = loop {
            if stop.load(Ordering::Relaxed) {
                let _ = child.kill();
            }
            match child.try_wait() {
                Ok(Some(status)) => break status,
                Ok(None) => thread::sleep(POLL_INTERVAL),
                Err(_) => {
                    if let Ok(mut running) = self.running.lock() {
                        running.remove(&id);
                    }
                    self.finish(id, false, None);
                    return;
                }
            }
        };

        // Let both pipes reach their end before `commandFinished`, so the
        // phone never prints output after the finish marker.
        if let Some(reader) = stdout_reader {
            let _ = reader.join();
        }
        if let Some(reader) = stderr_reader {
            let _ = reader.join();
        }

        if let Ok(mut running) = self.running.lock() {
            running.remove(&id);
        }
        self.finish(id, status.success(), status.code());
    }

    /// Terminate every command this phone started (`stop: true`).
    pub fn stop_all(&self) {
        if let Ok(running) = self.running.lock() {
            for stop in running.values() {
                stop.store(true, Ordering::Relaxed);
            }
        }
    }

    fn emit(&self, packet: Packet) {
        (self.send)(packet);
    }

    fn output(&self, id: u64, stdout: Option<String>, stderr: Option<String>) {
        self.emit(Packet::new(
            plugins::PACKET_TYPE_RUNCOMMAND_OUTPUT,
            json!({
                "commandOutput": true,
                "stdout": stdout.into_iter().collect::<Vec<_>>(),
                "stderr": stderr.into_iter().collect::<Vec<_>>(),
                "id": id
            }),
        ));
    }

    fn finish(&self, id: u64, success: bool, exit_code: Option<i32>) {
        self.emit(Packet::new(
            plugins::PACKET_TYPE_RUNCOMMAND_OUTPUT,
            json!({
                "commandFinished": true,
                "success": success,
                "exitCode": exit_code.unwrap_or(-1),
                "id": id
            }),
        ));
    }
}

/// The `commandList` packet KDE's plugin sends on connect and on request.
pub fn command_list_packet(commands: &Commands) -> Packet {
    Packet::new(
        plugins::PACKET_TYPE_RUNCOMMAND,
        json!({
            "commandList": commands.offered_list_json(),
            "canAddCommand": true
        }),
    )
}

/// Forward one stream back to the phone, one line per packet.
fn read_lines(
    reader: Option<impl std::io::Read + Send + 'static>,
    send: Sender,
    id: u64,
    stdout: bool,
) -> Option<thread::JoinHandle<()>> {
    let reader = reader?;
    Some(thread::spawn(move || {
        for line in BufReader::new(reader).lines().map_while(Result::ok) {
            let (stdout_lines, stderr_lines) = if stdout {
                (vec![line], Vec::new())
            } else {
                (Vec::new(), vec![line])
            };
            send(Packet::new(
                plugins::PACKET_TYPE_RUNCOMMAND_OUTPUT,
                json!({
                    "commandOutput": true,
                    "stdout": stdout_lines,
                    "stderr": stderr_lines,
                    "id": id
                }),
            ));
        }
    }))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_command_list_packet_carries_a_json_string() {
        let mut commands = Commands::default();
        commands.add_offered("Lock".to_owned(), "loginctl lock-session".to_owned());

        let packet = command_list_packet(&commands);

        assert_eq!(packet.kind, plugins::PACKET_TYPE_RUNCOMMAND);
        assert_eq!(packet.body["canAddCommand"], true);
        let list = packet.body["commandList"].as_str().expect("json string");
        let parsed: serde_json::Value = serde_json::from_str(list).expect("valid json");
        assert_eq!(parsed.as_object().unwrap().len(), 1);
    }

    #[test]
    fn running_a_command_reports_start_and_finish() {
        let sent = Arc::new(Mutex::new(Vec::new()));
        let sink = Arc::clone(&sent);
        let host = RunCommandHost::new(Arc::new(move |packet| {
            sink.lock().unwrap().push(packet);
        }));

        host.run_entry(CommandEntry {
            name: "Noop".to_owned(),
            command: "/bin/true".to_owned(),
        });

        let sent = sent.lock().unwrap();
        assert_eq!(
            sent.first()
                .and_then(|packet| packet.body["commandStarted"].as_bool()),
            Some(true)
        );
        let finished = sent.last().expect("a finished packet");
        assert_eq!(finished.body["commandFinished"].as_bool(), Some(true));
        assert_eq!(finished.body["success"].as_bool(), Some(true));
        assert_eq!(finished.body["exitCode"].as_i64(), Some(0));
    }

    #[test]
    fn command_output_is_forwarded() {
        let sent = Arc::new(Mutex::new(Vec::new()));
        let sink = Arc::clone(&sent);
        let host = RunCommandHost::new(Arc::new(move |packet| {
            sink.lock().unwrap().push(packet);
        }));

        host.run_entry(CommandEntry {
            name: "Greet".to_owned(),
            command: "/bin/echo hello".to_owned(),
        });

        let sent = sent.lock().unwrap();
        assert!(sent.iter().any(|packet| {
            packet.body["stdout"]
                .as_array()
                .is_some_and(|lines| lines.iter().any(|line| line == "hello"))
        }));
    }

    #[test]
    fn a_unknown_key_does_nothing() {
        let sent = Arc::new(Mutex::new(Vec::new()));
        let sink = Arc::clone(&sent);
        let host = RunCommandHost::new(Arc::new(move |packet| {
            sink.lock().unwrap().push(packet);
        }));

        host.run("not-a-key");

        assert!(sent.lock().unwrap().is_empty());
    }
}
