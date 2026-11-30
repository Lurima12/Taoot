// SPDX-License-Identifier: GPL-3.0-or-later

//! One scrcpy child process (M4).
//!
//! The session owns the child, streams its output to the UI over an
//! `async_channel`, and reaps it on exit. `core/` stays free of GTK imports.

use std::io::{BufRead, BufReader, Read};
use std::process::{Child, Command, Stdio};
use std::sync::{Arc, Mutex, mpsc};
use std::thread;

use async_channel::{Receiver, Sender};

use crate::core::toolchain::Toolchain;

#[derive(Clone, Debug, PartialEq, Eq)]
pub enum SessionEvent {
    /// One line from scrcpy's stdout or stderr.
    Output(String),
    /// The child ended; the value is its exit code when the platform has one.
    Exited(Option<i32>),
}

/// A handle to at most one running scrcpy process. Cloning shares the child.
#[derive(Clone)]
pub struct Session {
    child: Arc<Mutex<Option<Child>>>,
    sender: Sender<SessionEvent>,
}

impl Session {
    pub fn new() -> (Self, Receiver<SessionEvent>) {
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

    /// Spawn scrcpy with an argument vector. The selected device is already
    /// pinned by `-s` in `args`, so a session cannot fall back to another
    /// phone (C3).
    pub fn start(&self, toolchain: &Toolchain, args: &[String]) -> Result<(), String> {
        let mut slot = self.child.lock().expect("child slot");
        if slot.is_some() {
            return Err("a mirroring session is already running".to_owned());
        }

        let mut command = Command::new(&toolchain.scrcpy);
        command
            .args(args)
            .stdin(Stdio::null())
            .stdout(Stdio::piped())
            .stderr(Stdio::piped());
        toolchain.configure(&mut command);

        let mut child = command
            .spawn()
            .map_err(|err| format!("{}: {err}", toolchain.scrcpy.display()))?;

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
            // Both pipes must reach EOF before `wait`, or a full pipe would
            // block the child and the wait would never return.
            let _ = done_receiver.recv();
            let _ = done_receiver.recv();

            let status = child_slot
                .lock()
                .expect("child slot")
                .take()
                .and_then(|mut child| child.wait().ok());
            let code = status.and_then(|status| status.code());
            let _ = sender.send_blocking(SessionEvent::Exited(code));
        });

        Ok(())
    }

    /// Ask scrcpy to end. The waiter reaps it and emits `Exited`.
    pub fn stop(&self) {
        if let Some(child) = self.child.lock().expect("child slot").as_mut() {
            let _ = child.kill();
        }
    }
}

impl Drop for Session {
    fn drop(&mut self) {
        self.stop();
    }
}

fn spawn_reader<R>(reader: Option<R>, sender: Sender<SessionEvent>, done: mpsc::Sender<()>)
where
    R: Read + Send + 'static,
{
    let Some(reader) = reader else {
        let _ = done.send(());
        return;
    };

    thread::spawn(move || {
        for line in BufReader::new(reader).lines().map_while(Result::ok) {
            if sender.send_blocking(SessionEvent::Output(line)).is_err() {
                break;
            }
        }
        let _ = done.send(());
    });
}
