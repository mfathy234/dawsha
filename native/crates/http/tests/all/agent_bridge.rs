//! The rules an agent's HTTP command must pass: its own project only, access, approval, masking and file paths.

use dawsha_http::agent::{
    AgentAccess, AgentHost, AgentReply, AgentSettings, Approval, HttpAgentBridge, PaneIdentity,
    ACCESS_OFF,
};
use serde_json::{json, Value};
use std::io::{Read, Write};
use std::net::TcpListener;
use std::path::PathBuf;
use std::sync::atomic::{AtomicBool, AtomicUsize, Ordering};
use std::sync::{Arc, Mutex};

const SECRET: &str = "s3cr3t-value-9000";

#[derive(Default)]
struct State {
    settings: AgentSettings,
    cwd: String,
    url: String,
    allow: bool,
    change_while_waiting: bool,
    changed: bool,
    shown: Vec<Approval>,
}

#[derive(Clone, Default)]
struct Fake(Arc<Mutex<State>>);

impl AgentHost for Fake {
    fn authenticate(&self, pane_id: &str, token: &str) -> Option<PaneIdentity> {
        (pane_id == "1" && token == "token").then(|| PaneIdentity {
            pane_id: "1".into(),
            agent: "claude".into(),
            cwd: self.0.lock().unwrap().cwd.clone(),
        })
    }

    fn settings(&self) -> AgentSettings {
        self.0.lock().unwrap().settings.clone()
    }

    fn load_workspace(&self, project: &str) -> Result<Value, String> {
        let state = self.0.lock().unwrap();
        let name = std::path::Path::new(project)
            .file_name()
            .unwrap()
            .to_string_lossy()
            .into_owned();
        let extra = if state.changed { "changed" } else { "first" };
        Ok(json!({
            "collections": [{"id": "c", "name": name, "auth": {"type": "none"},
                "variables": [{"key": "mark", "value": extra, "enabled": true}],
                "order": ["r"], "folders": {}, "requests": {"r": {
                    "id": "r", "name": "Echo", "kind": "http", "method": "POST", "url": state.url,
                    "params": [], "pathVariables": [], "headers": [],
                    "body": {"type": "raw", "text": "{{key}}"}, "auth": {"type": "none"},
                    "scripts": {}, "settings": {}}}}],
            "environments": [],
            "globals": [{"key": "key", "type": "secret", "currentValue": SECRET, "enabled": true}],
        }))
    }

    fn active_environment(&self, _: &str) -> Option<String> {
        None
    }

    fn approve(&self, approval: Approval) -> bool {
        let mut state = self.0.lock().unwrap();
        state.shown.push(approval);
        state.changed = state.change_while_waiting;
        state.allow
    }

    fn cancel_flag(&self, _: &str) -> Arc<AtomicBool> {
        Arc::default()
    }

    fn record(&self, _: &str, entry: Value) {
        assert!(!entry.to_string().contains(SECRET));
    }

    fn mocks(&self, _: &str, _: &Value) -> Vec<Value> {
        Vec::new()
    }

    fn set_mock(&self, _: &str, _: &str, _: bool) -> Result<Value, String> {
        Err("none".into())
    }
}

/// A server on a free local port that echoes the body back, in the body and a header, and counts what reached it.
fn echo() -> (String, Arc<AtomicUsize>) {
    let listener = TcpListener::bind("127.0.0.1:0").unwrap();
    let url = format!("http://{}/echo", listener.local_addr().unwrap());
    let hits = Arc::new(AtomicUsize::new(0));
    let counted = hits.clone();
    std::thread::spawn(move || {
        for mut stream in listener.incoming().flatten() {
            counted.fetch_add(1, Ordering::SeqCst);
            let mut seen = Vec::new();
            let mut chunk = [0; 1024];
            while !String::from_utf8_lossy(&seen).contains(SECRET) {
                match stream.read(&mut chunk) {
                    Ok(0) | Err(_) => break,
                    Ok(n) => seen.extend_from_slice(&chunk[..n]),
                }
            }
            let _ = write!(
                stream,
                "HTTP/1.1 200 OK\r\nConnection: close\r\nX-Echo: {SECRET}\r\nContent-Length: {}\r\n\r\n{SECRET}",
                SECRET.len()
            );
        }
    });
    (url, hits)
}

struct Rig {
    host: Fake,
    bridge: Arc<HttpAgentBridge<Fake>>,
    hits: Arc<AtomicUsize>,
    folder: PathBuf,
}

impl Rig {
    fn new(name: &str, access: AgentAccess) -> Self {
        let folder =
            std::env::temp_dir().join(format!("dawsha-agent-{name}-{}", crate::support::unique()));
        std::fs::create_dir_all(folder.join("shop")).unwrap();
        let (url, hits) = echo();
        let host = Fake::default();
        {
            let mut state = host.0.lock().unwrap();
            state.cwd = folder.join("shop").to_string_lossy().into_owned();
            state.url = url;
            state.settings.access = access;
            state.allow = true;
        }
        let bridge = Arc::new(HttpAgentBridge::new(host.clone()));
        Self {
            host,
            bridge,
            hits,
            folder,
        }
    }

    fn run(&self, words: &[&str]) -> AgentReply {
        let args: Vec<String> = std::iter::once("http")
            .chain(words.iter().copied())
            .map(str::to_owned)
            .collect();
        self.bridge.handle(&args, "1", "token")
    }

    fn hits(&self) -> usize {
        self.hits.load(Ordering::SeqCst)
    }
}

impl Drop for Rig {
    fn drop(&mut self) {
        let _ = std::fs::remove_dir_all(&self.folder);
    }
}

#[test]
fn only_the_workspace_of_the_panes_own_folder_is_reached() {
    let rig = Rig::new("project", AgentAccess::NeverAsk);
    let list = rig.run(&["list"]);
    assert!(list.out.contains("shop/Echo"), "{}", list.out);
    let other = rig.run(&["run", "bank/Echo"]);
    assert!(!other.ok && other.out.contains("No saved HTTP request"));
    let stranger = rig
        .bridge
        .handle(&["http".into(), "list".into()], "1", "wrong");
    assert!(stranger.out.contains("unauthorized") && !stranger.out.contains("shop"));
}

#[test]
fn access_off_refuses_every_command() {
    let rig = Rig::new("off", AgentAccess::NeverAsk);
    assert!(rig.run(&["list"]).ok);
    rig.host.0.lock().unwrap().settings.access = AgentAccess::Off;
    for words in [&["list"][..], &["last"], &["run", "shop/Echo"]] {
        let reply = rig.run(words);
        assert!(!reply.ok && reply.out.contains(ACCESS_OFF), "{}", reply.out);
    }
    assert_eq!(rig.hits(), 0);
}

#[test]
fn a_denied_or_changed_request_is_never_sent() {
    let rig = Rig::new("denied", AgentAccess::AskAll);
    rig.host.0.lock().unwrap().allow = false;
    assert!(rig.run(&["run", "shop/Echo"]).out.contains("\"denied\""));
    {
        let mut state = rig.host.0.lock().unwrap();
        state.allow = true;
        state.change_while_waiting = true;
    }
    let changed = rig.run(&["run", "shop/Echo"]);
    assert!(
        changed.out.contains("changed while waiting"),
        "{}",
        changed.out
    );
    assert_eq!(rig.hits(), 0);
}

#[test]
fn secrets_are_masked_in_the_prompt_the_result_and_the_last_response() {
    let rig = Rig::new("mask", AgentAccess::AskAll);
    let sent = rig.run(&["run", "shop/Echo"]);
    assert!(sent.ok, "{}", sent.out);
    assert_eq!(rig.hits(), 1);
    let last = rig.run(&["last"]);
    let shown = format!("{:?}", rig.host.0.lock().unwrap().shown);
    for text in [&sent.out, &last.out, &shown] {
        assert!(!text.contains(SECRET), "{text}");
    }
    assert!(sent.out.contains("\u{2022}\u{2022}\u{2022}\u{2022}"));
}

#[test]
fn files_outside_the_project_are_refused() {
    let rig = Rig::new("files", AgentAccess::NeverAsk);
    std::fs::write(rig.folder.join("outside.csv"), "a\n1\n").unwrap();
    for file in ["../outside.csv", r"\\server\share\rows.csv"] {
        let reply = rig.run(&["runner", "shop", "--data", file]);
        assert!(
            !reply.ok && reply.out.contains("inside the project folder"),
            "{}",
            reply.out
        );
    }
    assert_eq!(rig.hits(), 0);
}
