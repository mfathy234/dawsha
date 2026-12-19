//! End to end through the real supervisor program: shells and the coding agents run in its PTYs, a
//! window reconnects and still sees them. Needs the agent CLIs installed, so it is ignored by default:
//!   cargo test -p dawsha-supervisor --test agents -- --ignored --nocapture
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
#[ignore = "needs claude, codex and agy installed"]
fn shells_and_agents_run_and_survive_a_reconnect() {
    let sup = Supervisor::start();
    let mut conn = sup.connect();
    let mut screens = Screens::default();

    let runs = [
        (
            "shell",
            &[
                "powershell.exe",
                "-NoLogo",
                "-NoProfile",
                "-Command",
                "Write-Output ('shell-' + 'ok'); Start-Sleep 60",
            ][..],
        ),
        (
            "claude",
            &[
                "cmd.exe",
                "/c",
                "claude --version & ping -n 60 127.0.0.1 >nul",
            ][..],
        ),
        (
            "codex",
            &[
                "cmd.exe",
                "/c",
                "codex --version & ping -n 60 127.0.0.1 >nul",
            ][..],
        ),
        (
            "agy",
            &["cmd.exe", "/c", "agy --version & ping -n 60 127.0.0.1 >nul"][..],
        ),
    ];
    for (i, (name, command)) in runs.iter().enumerate() {
        spawn(&mut conn, command);
        let shown = pump_until(&mut conn, &mut screens, 45, |s| {
            s.1.get(i).is_some_and(|id| {
                let t = s.text(*id);
                if *name == "shell" {
                    t.contains("shell-ok")
                } else {
                    t.chars().any(|c| c.is_ascii_digit()) && t.contains('.')
                }
            })
        });
        let text = screens
            .1
            .get(i)
            .map(|id| screens.text(*id))
            .unwrap_or_default();
        println!("--- {name}\n{}", text.trim());
        assert!(shown, "{name} printed nothing recognisable");
    }

    // The window goes away and a new one connects: every session is still there with its screen.
    drop(conn);
    let mut again = sup.connect();
    let mut seen = Screens::default();
    let all = pump_until(&mut again, &mut seen, 15, |s| s.1.len() == runs.len());
    assert!(
        all,
        "after reconnect saw {} of {} sessions",
        seen.1.len(),
        runs.len()
    );
    assert!(
        seen.0
            .values()
            .any(|s| s.lines.iter().any(|l| l.contains("shell-ok"))),
        "shell screen survived"
    );
    println!("--- reconnect: {} sessions restored", seen.1.len());
}
