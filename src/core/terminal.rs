// SPDX-License-Identifier: GPL-3.0-or-later

//! One-shot adb console (M8, DESIGN S4).
//!
//! The user types adb subcommands (`install app.apk`, `shell ls /sdcard`), not
//! `adb ...`. The selected device is pinned with `-s`; global adb options are
//! rejected. Commands are argument vectors, never shell strings.

use std::io::{BufRead, BufReader, Read};
use std::process::{Child, Command, Stdio};
use std::sync::{Arc, Mutex, mpsc};
use std::thread;

use async_channel::{Receiver, Sender};

use crate::core::options::split_raw_args;
use crate::core::toolchain::Toolchain;

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct CommandSpec {
    pub argv: Vec<String>,
    pub confirm: bool,
    pub reason: Option<String>,
}

pub fn parse(line: &str, serial: &str) -> Result<Option<CommandSpec>, String> {
    let trimmed = line.trim();
    if trimmed.is_empty() {
        return Ok(None);
    }

    let mut parts = split_raw_args(trimmed)?;
    if parts.is_empty() {
        return Ok(None);
    }

    if parts[0] == "adb" {
        return Err("Omit the adb prefix; the console is already bound to the device".to_owned());
    }
    if parts[0].starts_with('-') {
        return Err(
            "adb global options are not allowed here; select the device in Taoot instead"
                .to_owned(),
        );
    }

    let subcommand = parts.remove(0);
    if subcommand == "shell" && parts.is_empty() {
        return Err("Interactive adb shell is not supported; type shell <command>".to_owned());
    }
    if matches!(
        subcommand.as_str(),
        "install" | "uninstall" | "push" | "pull" | "sideload"
    ) && parts.is_empty()
    {
        return Err(format!("{subcommand} needs at least one argument"));
    }

    let mut argv = vec!["-s".to_owned(), serial.to_owned(), subcommand.clone()];
    argv.extend(parts.iter().cloned());

    let (confirm, reason) = classify(&subcommand, &parts);
    Ok(Some(CommandSpec {
        argv,
        confirm,
        reason,
    }))
}

fn classify(subcommand: &str, args: &[String]) -> (bool, Option<String>) {
    let reason = match subcommand {
        "uninstall" => Some("Uninstalling an app removes its data.".to_owned()),
        "reboot" => Some("The phone will reboot and the connection will drop.".to_owned()),
        "sideload" => Some("Sideloading writes a system update package.".to_owned()),
        "shell" => {
            let first = args.first().map(String::as_str).unwrap_or("");
            match first {
                "rm" => Some("rm deletes files on the phone.".to_owned()),
                "dd" | "mkfs" | "mkfs.ext4" | "wipe" => {
                    Some("This command can destroy storage.".to_owned())
                }
                "pm" if args.get(1).map(String::as_str) == Some("clear") => {
                    Some("pm clear deletes the app's data.".to_owned())
                }
                "pm" if args.get(1).map(String::as_str) == Some("uninstall") => {
                    Some("Uninstalling an app removes its data.".to_owned())
                }
                "su" => Some("This runs as root.".to_owned()),
                _ => None,
            }
        }
        _ => None,
    };

    (reason.is_some(), reason)
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub enum TerminalEvent {
    Line(String),
    Exited(Option<i32>),
}

/// One adb command at a time, with streaming stdout/stderr.
#[derive(Clone)]
pub struct Terminal {
    child: Arc<Mutex<Option<Child>>>,
    sender: Sender<TerminalEvent>,
}

impl Terminal {
    pub fn new() -> (Self, Receiver<TerminalEvent>) {
        let (sender, receiver) = async_channel::unbounded();
        (
            Self {
                child: Arc::new(Mutex::new(None)),
                sender,
            },
            receiver,
        )
    }

    pub fn is_running(&self) -> bool {
        self.child.lock().expect("child slot").is_some()
    }

    pub fn start(&self, toolchain: &Toolchain, argv: &[String]) -> Result<(), String> {
        let mut slot = self.child.lock().expect("child slot");
        if slot.is_some() {
            return Err("a command is already running".to_owned());
        }

        let mut command = Command::new(&toolchain.adb);
        command
            .args(argv)
            .stdin(Stdio::null())
            .stdout(Stdio::piped())
            .stderr(Stdio::piped());
        toolchain.configure(&mut command);

        let mut child = command
            .spawn()
            .map_err(|err| format!("{}: {err}", toolchain.adb.display()))?;

        let stdout = child.stdout.take();
        let stderr = child.stderr.take();
        *slot = Some(child);
        drop(slot);

        let (done_sender, done_receiver) = mpsc::channel();
        spawn_reader(stdout, self.sender.clone(), done_sender.clone());
        spawn_reader(stderr, self.sender.clone(), done_sender.clone());
        drop(done_sender);

        let child_slot = Arc::clone(&self.child);
        let sender = self.sender.clone();
        thread::spawn(move || {
            let _ = done_receiver.recv();
            let _ = done_receiver.recv();
            let status = child_slot
                .lock()
                .expect("child slot")
                .take()
                .and_then(|mut child| child.wait().ok());
            let code = status.and_then(|status| status.code());
            let _ = sender.send_blocking(TerminalEvent::Exited(code));
        });

        Ok(())
    }

    pub fn cancel(&self) {
        if let Some(child) = self.child.lock().expect("child slot").as_mut() {
            let _ = child.kill();
        }
    }
}

fn spawn_reader<R>(reader: Option<R>, sender: Sender<TerminalEvent>, done: mpsc::Sender<()>)
where
    R: Read + Send + 'static,
{
    let Some(reader) = reader else {
        let _ = done.send(());
        return;
    };

    thread::spawn(move || {
        for line in BufReader::new(reader).lines().map_while(Result::ok) {
            if sender.send_blocking(TerminalEvent::Line(line)).is_err() {
                break;
            }
        }
        let _ = done.send(());
    });
}

#[cfg(test)]
mod tests {
    use super::*;

    const SERIAL: &str = "ABC123DEF456";

    #[test]
    fn maps_shortcuts_to_adb_argv() {
        let spec = parse("install app.apk", SERIAL).unwrap().unwrap();
        assert_eq!(spec.argv, vec!["-s", SERIAL, "install", "app.apk"]);
        assert!(!spec.confirm);

        let spec = parse("shell ls /sdcard", SERIAL).unwrap().unwrap();
        assert_eq!(spec.argv, vec!["-s", SERIAL, "shell", "ls", "/sdcard"]);
        assert!(!spec.confirm);

        let spec = parse("push 'my file.txt' /sdcard/Download", SERIAL)
            .unwrap()
            .unwrap();
        assert_eq!(
            spec.argv,
            vec!["-s", SERIAL, "push", "my file.txt", "/sdcard/Download"]
        );
    }

    #[test]
    fn marks_destructive_commands_for_confirmation() {
        assert!(
            parse("uninstall com.example", SERIAL)
                .unwrap()
                .unwrap()
                .confirm
        );
        assert!(parse("reboot", SERIAL).unwrap().unwrap().confirm);
        assert!(
            parse("sideload update.zip", SERIAL)
                .unwrap()
                .unwrap()
                .confirm
        );
        assert!(
            parse("shell rm -rf /sdcard/x", SERIAL)
                .unwrap()
                .unwrap()
                .confirm
        );
        assert!(
            parse("shell pm clear com.example", SERIAL)
                .unwrap()
                .unwrap()
                .confirm
        );
    }

    #[test]
    fn rejects_adb_prefix_global_options_and_interactive_shell() {
        assert!(parse("adb devices", SERIAL).is_err());
        assert!(parse("-s other install app.apk", SERIAL).is_err());
        assert!(parse("shell", SERIAL).is_err());
        assert!(parse("install", SERIAL).is_err());
        assert!(parse("shell 'oops", SERIAL).is_err());
    }

    #[test]
    fn empty_lines_are_ignored() {
        assert_eq!(parse("", SERIAL).unwrap(), None);
        assert_eq!(parse("   ", SERIAL).unwrap(), None);
    }
}
