//! What guards the computer: a phone cannot answer a prompt without the permission, cannot answer
//! a later prompt by mistake, cannot reach the server any other way than through the current
//! tunnel, and loses its open sockets the moment it loses the right to them.

use dawsha_remote::approvals::Tracker;
use dawsha_remote::guard::{check_input, SessionScreen};
use dawsha_remote::prompt_card::extract;
use dawsha_remote::{
    Capabilities, Device, DeviceRepository, Mailbox, Permissions, RemoteAuth, RemoteServer,
    RemoteState, TerminalScreen,
};
use serde_json::{json, Value};
use std::collections::BTreeMap;
use std::io::{BufRead, BufReader, Read, Write};
use std::net::{SocketAddr, TcpStream};
use std::sync::atomic::{AtomicU64, Ordering};
use std::sync::{Arc, Mutex};
use std::time::{Duration, Instant};

const ORIGIN: &str = "https://phone.example";
const ID: &str = "s-0000000000000001";
const COMMAND: &str = "Bash command\ncargo test -q\nDo you want to proceed?\n❯ 1. Yes\n  2. No";
const QUESTION: &str = "Would you like to use the new plan?\n❯ 1. Yes\n  2. No";

#[derive(Default)]
struct Secrets(BTreeMap<String, Vec<u8>>);

impl dawsha_devtools::SecretStore for Secrets {
    fn save(&mut self, key: &str, _algorithm: &str, value: &[u8]) -> Result<(), String> {
        self.0.insert(key.into(), value.into());
        Ok(())
    }
    fn load(&self, key: &str) -> Result<Option<Vec<u8>>, String> {
        Ok(self.0.get(key).cloned())
    }
    fn delete(&mut self, key: &str) -> Result<(), String> {
        self.0.remove(key);
        Ok(())
    }
}

#[derive(Default)]
struct Devices(Mutex<Vec<Device>>);

impl DeviceRepository for Devices {
    fn load(&self) -> Result<Vec<Device>, String> {
        Ok(self.0.lock().expect("devices").clone())
    }
    fn save(&self, devices: &[Device]) -> Result<(), String> {
        *self.0.lock().expect("devices") = devices.to_vec();
        Ok(())
    }
}

/// The window: one agent terminal whose screen the test writes, guarded by the real rules.
struct Window {
    screen: Mutex<String>,
    typed: Mutex<Vec<String>>,
    tracker: Mutex<Tracker>,
    permissions: Permissions,
}

impl Window {
    fn new(permissions: &Permissions) -> Arc<Self> {
        Arc::new(Self {
            screen: Mutex::new("ready".into()),
            typed: Mutex::default(),
            tracker: Mutex::default(),
            permissions: permissions.clone(),
        })
    }

    fn show(&self, text: &str) {
        *self.screen.lock().expect("screen") = text.into();
    }

    fn shown(&self) -> String {
        self.screen.lock().expect("screen").clone()
    }

    fn typed(&self) -> Vec<String> {
        self.typed.lock().expect("typed").clone()
    }
}

impl RemoteState for Window {
    fn snapshot(&self, device_id: &str, device_name: &str, permissions: Value) -> Value {
        json!({"device":{"id":device_id,"name":device_name},"permissions":permissions,
               "projects":[],"terminals":[{"id":ID,"agent":"claude"}]})
    }
    fn write_terminal(&self, _id: &str, input: &str) -> Result<(), String> {
        let tail = self.shown();
        check_input(screen(&tail), input, self.permissions.get(), true)?;
        self.typed.lock().expect("typed").push(input.into());
        Ok(())
    }
    fn terminal_screen(&self, _id: &str) -> Option<TerminalScreen> {
        Some(TerminalScreen {
            cols: 80,
            rows: 24,
            lines: self.shown().lines().map(str::to_owned).collect(),
            cursor: String::new(),
            info: json!({"id":ID,"agent":"claude"}),
        })
    }
    fn stop_session(&self, _id: &str) -> bool {
        false
    }
    fn send_chat(&self, _id: &str, text: &str) -> Result<Value, String> {
        self.typed.lock().expect("typed").push(format!("{text}\r"));
        Ok(json!({"ok":true}))
    }
    fn list_approvals(&self) -> Result<Value, String> {
        let card = extract(&self.shown(), "claude");
        let mut tracker = self.tracker.lock().expect("tracker");
        let offer = tracker.observe(ID, card.as_ref(), 1);
        let items = card.zip(offer).map(|(card, offer)| {
            json!({"id":ID,"kind":card.kind.name(),"summary":card.summary,
                   "fingerprint":offer.fingerprint,"canAllow":true})
        });
        Ok(json!({"items":items.into_iter().collect::<Vec<_>>(),"history":[],"notify":false}))
    }
    fn approval_permission(&self, _id: &str) -> Result<String, String> {
        Ok("commands".into())
    }
    fn answer_approval(&self, request: Value) -> Result<Value, String> {
        let card = extract(&self.shown(), "claude");
        let fingerprint = request["fingerprint"].as_str().unwrap_or_default();
        let allow = request["allow"].as_bool() == Some(true);
        self.tracker.lock().expect("tracker").take(
            ID,
            card.as_ref(),
            fingerprint,
            allow.then_some((None, false)),
            1,
        )?;
        let key = if allow { "\r" } else { "\u{1b}" };
        self.typed.lock().expect("typed").push(key.into());
        Ok(json!({"ok":true,"reasonSent":false}))
    }
}

fn screen(tail: &str) -> SessionScreen<'_> {
    SessionScreen {
        label: "Claude Code",
        agent: "claude",
        tail,
        blocked: false,
        scrolled: false,
    }
}

fn may(commands: bool, answers: bool, messages: bool) -> Capabilities {
    Capabilities {
        commands,
        answers,
        messages,
        ..Capabilities::default()
    }
}

fn everything() -> Capabilities {
    Capabilities {
        commands: true,
        answers: true,
        messages: true,
        sessions: true,
        full_output: true,
    }
}

#[test]
fn typed_input_never_answers_a_prompt_without_the_matching_permission() {
    let pieces = [
        "1", "\r", "\n", "y", "2", "\t", "\u{1b}", "\u{1b}[B", "1\r", "11", "y\r", "go on\r", " ",
    ];
    for bits in 0..8 {
        let (commands, answers, messages) = (bits & 1 != 0, bits & 2 != 0, bits & 4 != 0);
        let permissions = may(commands, answers, messages);
        for (prompt, matching) in [(COMMAND, commands), (QUESTION, answers)] {
            for data in pieces {
                // Each request is judged alone, so a key split from its Enter gets no further.
                for guard_submits in [true, false] {
                    let sent =
                        check_input(screen(prompt), data, permissions, guard_submits).is_ok();
                    if !(messages && matching) {
                        assert!(!sent, "{data:?} reached a prompt with {permissions:?}");
                    }
                }
            }
            let text_and_enter = check_input(screen(prompt), "go on\r", permissions, true);
            assert!(
                text_and_enter.is_err(),
                "text must never be submitted into a prompt"
            );
        }
        let plain = check_input(screen("ready"), "go on\r", permissions, true);
        assert_eq!(plain.is_ok(), messages);
        let hidden = SessionScreen {
            scrolled: true,
            ..screen("old output")
        };
        assert!(check_input(hidden, "1", permissions, true).is_err());
    }
}

#[test]
fn a_late_answer_never_approves_a_later_prompt() {
    let card = |tail: &str| extract(tail, "claude").expect("a prompt");
    let first = card(COMMAND);
    let other = card(&COMMAND.replace("cargo test -q", "rm -rf build"));
    let mut tracker = Tracker::default();
    let old = tracker.observe(ID, Some(&first), 1).expect("offered");

    // Another command replaced it.
    let late = tracker.take(ID, Some(&other), &old.fingerprint, Some((None, false)), 2);
    assert!(late.is_err());

    // The very same command asked again after the first prompt went away.
    tracker.observe(ID, None, 3);
    let again = tracker.take(ID, Some(&first), &old.fingerprint, Some((None, false)), 4);
    assert!(again.is_err());

    // One answer only.
    let now = tracker.observe(ID, Some(&first), 5).expect("offered");
    assert!(tracker
        .take(ID, Some(&first), &now.fingerprint, Some((None, false)), 6)
        .is_ok());
    assert!(tracker
        .take(ID, Some(&first), &now.fingerprint, Some((None, false)), 7)
        .is_err());
    assert!(tracker.take(ID, None, &now.fingerprint, None, 8).is_err());
}

#[test]
fn a_request_that_ran_out_of_time_has_no_effect() {
    let (mailbox, window) = Mailbox::<&str, ()>::new(Duration::from_millis(5));
    assert!(mailbox.request("stop the session").is_err());
    let late = window.recv().expect("the request is still queued");
    std::thread::sleep(Duration::from_millis(5));
    assert!(late.live(Instant::now()).is_none());
}

struct Harness {
    server: RemoteServer,
    auth: RemoteAuth,
    window: Arc<Window>,
    permissions: Permissions,
    clock: Arc<AtomicU64>,
    runtime: tokio::runtime::Runtime,
}

fn harness() -> Harness {
    let runtime = tokio::runtime::Builder::new_multi_thread()
        .worker_threads(2)
        .enable_all()
        .build()
        .expect("runtime");
    let clock = Arc::new(AtomicU64::new(1_000));
    let time = clock.clone();
    let permissions = Permissions::default();
    let auth = RemoteAuth::new(
        Box::<Secrets>::default(),
        Arc::new(Devices::default()),
        move || time.load(Ordering::Relaxed),
    )
    .expect("auth")
    .with_permissions(permissions.clone());
    let window = Window::new(&permissions);
    let loopback = SocketAddr::from(([127, 0, 0, 1], 0));
    let server = runtime
        .block_on(RemoteServer::start(loopback, auth.clone(), window.clone()))
        .expect("loopback server");
    Harness {
        server,
        auth,
        window,
        permissions,
        clock,
        runtime,
    }
}

impl Harness {
    fn open(&self) {
        self.server.set_tunnel_origin(Some(ORIGIN));
    }

    fn connect(&self) -> TcpStream {
        let stream = TcpStream::connect(self.server.address).expect("connect");
        stream
            .set_read_timeout(Some(Duration::from_secs(5)))
            .expect("timeout");
        stream
    }

    fn send(&self, head: &str, body: &str) -> String {
        let mut stream = self.connect();
        write!(
            stream,
            "{head}Connection: close\r\nContent-Type: application/json\r\nContent-Length: {}\r\n\r\n{body}",
            body.len()
        )
        .expect("write");
        let mut response = String::new();
        stream.read_to_string(&mut response).expect("response");
        response
    }

    fn request(&self, method: &str, path: &str, cookie: &str, body: &str) -> String {
        let head = format!(
            "{method} {path} HTTP/1.1\r\nHost: phone.example\r\nOrigin: {ORIGIN}\r\nCookie: {cookie}\r\n"
        );
        self.send(&head, body)
    }

    /// Pairs the way the page does and returns the cookie the server set.
    fn pair(&self) -> String {
        let code = self.auth.create_pairing_code().expect("code").code;
        let body = json!({"code":code,"deviceName":"Phone"}).to_string();
        let response = self.request("POST", "/dawsha/api/pair", "", &body);
        response
            .lines()
            .find_map(|line| line.strip_prefix("set-cookie: "))
            .and_then(|line| line.split(';').next())
            .expect("cookie")
            .to_owned()
    }

    fn socket(&self, path: &str, cookie: &str) -> BufReader<TcpStream> {
        let mut stream = self.connect();
        write!(
            stream,
            "GET {path} HTTP/1.1\r\nHost: phone.example\r\nOrigin: {ORIGIN}\r\nCookie: {cookie}\r\nConnection: Upgrade\r\nUpgrade: websocket\r\nSec-WebSocket-Version: 13\r\nSec-WebSocket-Key: dGhlIHNhbXBsZSBub25jZQ==\r\n\r\n"
        )
        .expect("handshake");
        let mut reader = BufReader::new(stream);
        let mut status = String::new();
        reader.read_line(&mut status).expect("status");
        assert!(status.starts_with("HTTP/1.1 101"), "{status}");
        loop {
            let mut header = String::new();
            reader.read_line(&mut header).expect("header");
            if header == "\r\n" {
                return reader;
            }
        }
    }
}

/// One server frame: its opcode and payload. Server frames are never masked.
fn read_frame(socket: &mut BufReader<TcpStream>) -> (u8, Vec<u8>) {
    let mut head = [0_u8; 2];
    socket.read_exact(&mut head).expect("frame head");
    let length = match head[1] {
        126 => {
            let mut wide = [0_u8; 2];
            socket.read_exact(&mut wide).expect("length");
            usize::from(u16::from_be_bytes(wide))
        }
        127 => {
            let mut wide = [0_u8; 8];
            socket.read_exact(&mut wide).expect("length");
            usize::try_from(u64::from_be_bytes(wide)).expect("length fits")
        }
        short => usize::from(short),
    };
    let mut payload = vec![0; length];
    socket.read_exact(&mut payload).expect("payload");
    (head[0] & 0x0f, payload)
}

/// The next `{event,data}` message, skipping pings.
fn event(socket: &mut BufReader<TcpStream>) -> (String, Value) {
    loop {
        let (opcode, payload) = read_frame(socket);
        if opcode == 1 {
            let value: Value = serde_json::from_slice(&payload).expect("json");
            let name = value["event"].as_str().unwrap_or_default().to_owned();
            return (name, value["data"].clone());
        }
        assert_eq!(opcode, 9, "the socket closed early");
    }
}

/// Reads until the close frame and returns its code.
fn close_code(socket: &mut BufReader<TcpStream>) -> u16 {
    loop {
        let (opcode, payload) = read_frame(socket);
        if opcode == 8 {
            return u16::from_be_bytes([payload[0], payload[1]]);
        }
    }
}

#[test]
fn only_the_current_tunnel_is_answered() {
    let harness = harness();
    let health = |host: &str, origin: &str| {
        let origin = if origin.is_empty() {
            String::new()
        } else {
            format!("Origin: {origin}\r\n")
        };
        let head = format!("GET /dawsha/api/health HTTP/1.1\r\nHost: {host}\r\n{origin}");
        harness.send(&head, "")
    };
    assert!(health("phone.example", "").starts_with("HTTP/1.1 503"));
    harness.open();
    assert!(health("phone.example", "").starts_with("HTTP/1.1 200"));
    assert!(health("phone.example:443", ORIGIN).starts_with("HTTP/1.1 200"));
    assert!(health("evil.example", "").starts_with("HTTP/1.1 403"));
    assert!(health("127.0.0.1", "").starts_with("HTTP/1.1 403"));
    assert!(health("phone.example", "https://evil.example").starts_with("HTTP/1.1 403"));
    let no_origin = harness.send(
        "POST /dawsha/api/pair HTTP/1.1\r\nHost: phone.example\r\n",
        "{}",
    );
    assert!(no_origin.starts_with("HTTP/1.1 403"));
    harness.server.set_tunnel_origin(None);
    assert!(health("phone.example", "").starts_with("HTTP/1.1 503"));
}

#[test]
fn losing_the_right_to_listen_closes_the_socket_at_once() {
    let harness = harness();
    harness.open();
    harness.permissions.set(everything());
    let output = format!("/dawsha/api/terminal/output?id={ID}");
    let approvals = "/dawsha/api/approvals/stream";

    let cookie = harness.pair();
    let mut screen = harness.socket(&output, &cookie);
    let mut prompts = harness.socket(approvals, &cookie);
    assert_eq!(event(&mut screen).0, "snapshot");
    assert_eq!(event(&mut prompts).0, "approvals");
    harness.permissions.set(may(false, false, true));
    assert_eq!(event(&mut screen).0, "denied");
    assert_eq!(close_code(&mut screen), 1008);
    assert_eq!(event(&mut prompts).0, "denied");
    assert_eq!(close_code(&mut prompts), 1008);
    let refused = harness.request("GET", "/dawsha/api/approvals", &cookie, "");
    assert!(refused.starts_with("HTTP/1.1 403"));

    harness.permissions.set(everything());
    let mut screen = harness.socket(&output, &cookie);
    assert_eq!(event(&mut screen).0, "snapshot");
    let device = harness.auth.list_devices().expect("devices")[0].id.clone();
    assert!(harness.auth.revoke(&device));
    assert_eq!(event(&mut screen).0, "revoked");
    assert_eq!(close_code(&mut screen), 1008);
    let refused = harness.request("GET", "/dawsha/api/state", &cookie, "");
    assert!(refused.starts_with("HTTP/1.1 401"));

    let cookie = harness.pair();
    let mut screen = harness.socket(&output, &cookie);
    assert_eq!(event(&mut screen).0, "snapshot");
    harness
        .clock
        .fetch_add(31 * 24 * 60 * 60 * 1000, Ordering::Relaxed);
    assert_eq!(event(&mut screen).0, "revoked");
    assert_eq!(close_code(&mut screen), 1008);

    let cookie = harness.pair();
    let mut screen = harness.socket(&output, &cookie);
    assert_eq!(event(&mut screen).0, "snapshot");
    let Harness {
        mut server,
        runtime,
        ..
    } = harness;
    server.stop();
    assert_eq!(close_code(&mut screen), 1001);
    drop(runtime);
}

#[test]
fn a_phone_pairs_reads_types_answers_and_is_removed() {
    let harness = harness();
    harness.open();
    harness.permissions.set(everything());
    let cookie = harness.pair();

    let state = harness.request("GET", "/dawsha/api/state", &cookie, "");
    assert!(state.starts_with("HTTP/1.1 200"));
    assert!(state.contains("\"commands\":true") && state.contains(ID));

    let path = format!("/dawsha/api/terminal/output?id={ID}");
    let mut terminal = harness.socket(&path, &cookie);
    let (name, data) = event(&mut terminal);
    assert_eq!(name, "snapshot");
    assert!(data["output"].as_str().is_some_and(|o| o.contains("ready")));
    harness.window.show("working");
    let (name, data) = event(&mut terminal);
    assert_eq!(name, "output");
    assert!(data.as_str().is_some_and(|o| o.contains("working")));

    let message = json!({"id":ID,"text":"run the tests"}).to_string();
    let sent = harness.request("POST", "/dawsha/api/chat/send", &cookie, &message);
    assert!(sent.starts_with("HTTP/1.1 200"));
    let started = Instant::now();
    let key = json!({"id":ID,"data":"x"}).to_string();
    let typed = harness.request("POST", "/dawsha/api/terminal/input", &cookie, &key);
    assert!(typed.starts_with("HTTP/1.1 200"));
    println!("key press to window: {:?}", started.elapsed());

    harness.window.show(COMMAND);
    let listed = harness.request("GET", "/dawsha/api/approvals", &cookie, "");
    let body = listed.split("\r\n\r\n").nth(1).expect("body");
    let listed: Value = serde_json::from_str(body).expect("json");
    let fingerprint = listed["items"][0]["fingerprint"].clone();
    let answer = json!({"id":ID,"fingerprint":fingerprint,"allow":true}).to_string();
    let answered = harness.request("POST", "/dawsha/api/approvals/answer", &cookie, &answer);
    assert!(answered.starts_with("HTTP/1.1 200"), "{answered}");
    let twice = harness.request("POST", "/dawsha/api/approvals/answer", &cookie, &answer);
    assert!(twice.starts_with("HTTP/1.1 409"));
    assert_eq!(harness.window.typed(), ["run the tests\r", "x", "\r"]);

    let device = harness.auth.list_devices().expect("devices")[0].id.clone();
    assert!(harness.auth.revoke(&device));
    loop {
        let (name, _) = event(&mut terminal);
        if name == "revoked" {
            break;
        }
    }
    assert_eq!(close_code(&mut terminal), 1008);
    drop(harness.runtime);
}

#[test]
fn an_orchestrator_is_not_answered_or_paused_without_the_permission() {
    let harness = harness();
    harness.open();
    let cookie = harness.pair();
    let refused = |path: &str, body: Value| {
        let response = harness.request("POST", path, &cookie, &body.to_string());
        assert!(response.starts_with("HTTP/1.1 403"), "{path}: {response}");
    };
    let answer = json!({"run":"r1","question":"q1","answer":"Yes"});
    let pause = json!({"run":"r1","pause":true});

    harness.permissions.set(may(true, false, true));
    refused("/dawsha/api/runs/answer", answer);
    refused("/dawsha/api/runs/pause", pause);
}
