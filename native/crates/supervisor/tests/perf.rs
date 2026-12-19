//! Key-to-echo latency with nine streaming panes, the same scenario as the Electron baseline
//! (tests/perf/baseline.spec.ts, nine-streaming-panes). Needs Node; ignored by default:
//!   cargo test --release -p dawsha-supervisor --test perf -- --ignored --nocapture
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

struct Supervisor {
    child: Child,
    home: std::path::PathBuf,
    pipe: String,
}

impl Supervisor {
    fn start() -> Self {
        let tag = format!(
            "{}-{}",
            std::process::id(),
            Instant::now().elapsed().as_nanos()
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

    fn connect(&self) -> Client {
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
struct Client {
    inbox: Receiver<Message>,
    writer: Conn<std::io::Empty, Half>,
}

/// Screens as a window would see them: snapshots, then deltas applied on top.
#[derive(Default)]
struct Screens(BTreeMap<SessionId, Snapshot>, Vec<SessionId>);

impl Screens {
    fn take(&mut self, m: Message) {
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
    fn text(&self, id: SessionId) -> String {
        self.0
            .get(&id)
            .map(|s| s.lines.join("\n"))
            .unwrap_or_default()
    }
}

fn pump_until(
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

fn spawn(conn: &mut Client, command: &[&str]) {
    let msg = Message::Spawn {
        program: command[0].into(),
        args: command[1..].iter().map(|a| a.to_string()).collect(),
        cols: 100,
        rows: 30,
    };
    conn.writer.send(&msg).expect("send spawn");
}

#[test]
#[ignore = "perf measurement; needs node"]
fn key_to_echo_with_nine_streaming_panes() {
    let agent = std::path::PathBuf::from(env!("CARGO_MANIFEST_DIR"))
        .join("../../../tests/support/streamAgent.cjs");
    let agent = agent.to_string_lossy().to_string();
    let sup = Supervisor::start();
    let mut client = sup.connect();
    let mut screens = Screens::default();
    for i in 0..9 {
        let name = format!("claude{i}");
        spawn(&mut client, &["node", &agent, &name]);
    }
    assert!(
        pump_until(&mut client, &mut screens, 30, |s| s.1.len() == 9
            && s.1.iter().all(
                |id| s.text(*id).contains("READY") || s.text(*id).contains("Working")
            )),
        "nine panes started"
    );
    // Let the streams settle, as the Electron run waits before measuring.
    pump_until(&mut client, &mut screens, 15, |_| false);
    let target = screens.1[0];
    let last_echo = |s: &Screens| {
        let text = s.text(target);
        text.match_indices("@@KEY")
            .filter_map(|(i, _)| text[i + 5..].split("@@").next()?.parse::<u32>().ok())
            .max()
            .unwrap_or(0)
    };
    let mut times = Vec::new();
    for _ in 0..20 {
        let before = last_echo(&screens);
        let started = Instant::now();
        client
            .writer
            .send(&Message::Input {
                session: target,
                bytes: b"x".to_vec(),
            })
            .expect("send key");
        pump_until(&mut client, &mut screens, 10, |s| last_echo(s) > before);
        times.push(started.elapsed().as_millis() as u64);
        pump_until(&mut client, &mut screens, 1, |_| false);
    }
    times.sort_unstable();
    let pick = |p: f64| {
        times[((p * times.len() as f64).ceil() as usize)
            .saturating_sub(1)
            .min(times.len() - 1)]
    };
    println!(
        "key-to-echo ms over {} keys: min {} p50 {} p95 {} max {}",
        times.len(),
        times[0],
        pick(0.5),
        pick(0.95),
        times[times.len() - 1]
    );
    let pid = sup.child.id();
    let out = Command::new("powershell")
        .args([
            "-NoProfile",
            "-Command",
            &format!("(Get-Process -Id {pid}).PrivateMemorySize64 / 1MB"),
        ])
        .output()
        .expect("ps");
    println!(
        "supervisor private memory MiB: {}",
        String::from_utf8_lossy(&out.stdout).trim()
    );
    assert!(pick(0.95) < 10_000, "echo arrived");
}
