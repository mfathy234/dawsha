//! Helpers shared by the end-to-end tests: a real supervisor process and a window-like client.
#![allow(dead_code)]
use dawsha_core::conn::Conn;
use dawsha_core::handshake::Credential;
use dawsha_core::ids::SessionId;
use dawsha_core::message::Message;
use dawsha_core::snapshot::Snapshot;
use dawsha_supervisor::server::{connect, Half};
use std::collections::BTreeMap;
use std::process::{Child, Command};
use std::sync::mpsc::Receiver;
use std::time::{Duration, Instant};

pub struct Supervisor {
    pub child: Child,
    pub home: std::path::PathBuf,
    pub pipe: String,
}

impl Supervisor {
    pub fn start() -> Self {
        static COUNT: std::sync::atomic::AtomicUsize = std::sync::atomic::AtomicUsize::new(0);
        let tag = format!(
            "{}-{}",
            std::process::id(),
            COUNT.fetch_add(1, std::sync::atomic::Ordering::SeqCst)
        );
        let home = std::env::temp_dir().join(format!("dawsha-native-e2e-{tag}"));
        let pipe = format!("dawsha-native-e2e-{tag}");
        let child = Command::new(env!("CARGO_BIN_EXE_dawsha-supervisor"))
            .env("DAWSHA_NATIVE_HOME", &home)
            .env("DAWSHA_NATIVE_PIPE", &pipe)
            .spawn()
            .expect("start supervisor");
        Self { child, home, pipe }
    }

    pub fn connect(&self) -> Client {
        let end = Instant::now() + Duration::from_secs(10);
        loop {
            let key = std::fs::read(self.home.join("supervisor.key"))
                .ok()
                .and_then(|b| <[u8; 32]>::try_from(b.as_slice()).ok());
            if let Some(key) = key {
                if let Ok((mut reader, writer, _)) = connect(&self.pipe, Credential(key)) {
                    let (tx, inbox) = std::sync::mpsc::channel();
                    std::thread::spawn(move || {
                        while let Ok(Some(m)) = reader.recv() {
                            if tx.send(m).is_err() {
                                return;
                            }
                        }
                    });
                    return Client { inbox, writer };
                }
            }
            assert!(Instant::now() < end, "supervisor did not come up");
            std::thread::sleep(Duration::from_millis(100));
        }
    }
}

impl Drop for Supervisor {
    fn drop(&mut self) {
        let _ = self.child.kill();
        let _ = std::fs::remove_dir_all(&self.home);
    }
}

/// A connected window: messages arrive on `inbox` from a reader thread.
pub struct Client {
    pub inbox: Receiver<Message>,
    pub writer: Conn<std::io::Empty, Half>,
}

/// Screens as a window would see them: snapshots, then deltas applied on top.
#[derive(Default)]
pub struct Screens(pub BTreeMap<SessionId, Snapshot>, pub Vec<SessionId>);

impl Screens {
    pub fn take(&mut self, m: Message) {
        match m {
            Message::Snapshot(s) => {
                if !self.0.contains_key(&s.session) {
                    self.1.push(s.session);
                }
                self.0.insert(s.session, s);
            }
            Message::Delta(d) => {
                if let Some(next) = self.0.get(&d.session).and_then(|s| s.apply(&d).ok()) {
                    self.0.insert(d.session, next);
                }
            }
            _ => {}
        }
    }
    pub fn text(&self, id: SessionId) -> String {
        self.0
            .get(&id)
            .map(|s| s.lines.join("\n"))
            .unwrap_or_default()
    }
}

pub fn pump_until(
    client: &mut Client,
    screens: &mut Screens,
    secs: u64,
    mut done: impl FnMut(&Screens) -> bool,
) -> bool {
    let end = Instant::now() + Duration::from_secs(secs);
    while Instant::now() < end {
        if let Ok(m) = client.inbox.recv_timeout(Duration::from_millis(50)) {
            screens.take(m);
        }
        if done(screens) {
            return true;
        }
    }
    false
}

pub fn spawn(conn: &mut Client, command: &[&str]) {
    let msg = Message::Spawn {
        program: command[0].into(),
        args: command[1..].iter().map(|a| a.to_string()).collect(),
        cols: 100,
        rows: 30,
        cwd: String::new(),
    };
    conn.writer.send(&msg).expect("send spawn");
}
