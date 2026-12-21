#![allow(dead_code)]
//! Shared test helpers: temp folders under the system temp dir, and a fake language server that speaks LSP over in-process pipes.

use dawsha_lsp::framing::{encode, read_frame};
use dawsha_lsp::launch::{Launcher, Transport};
use dawsha_lsp::spec::ServerSpec;
use dawsha_lsp::types::Language;
use serde_json::Value;
use std::fs;
use std::io::{BufReader, Write};
use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicUsize, Ordering};
use std::sync::{Arc, Mutex};
use std::thread;

/// A fresh, canonical folder under the system temp dir, named with the process id so runs do not collide.
pub fn temp_dir(name: &str) -> PathBuf {
    let dir = std::env::temp_dir().join(format!("dawsha-lsp-{}-{}", std::process::id(), name));
    let _ = fs::remove_dir_all(&dir);
    fs::create_dir_all(&dir).expect("create temp folder");
    dawsha_git::real_path(&dir).expect("canonical temp folder")
}

/// Writes a file under a folder, creating its parents.
pub fn write(folder: &Path, rel: &str, text: &str) -> PathBuf {
    let path = folder.join(rel);
    if let Some(parent) = path.parent() {
        fs::create_dir_all(parent).expect("create parent folder");
    }
    fs::write(&path, text).expect("write file");
    path
}

/// What the fake server answers to a request: a result, an error, nothing at all, or it exits.
pub enum Answer {
    Result(Value),
    Error(i64, &'static str),
    Silent,
    Exit,
}

/// Sends one message to the client from the fake server.
pub type Sender = dyn Fn(Value) + Send + Sync;
/// Answers one message from the client; the closure sends extra messages if it wants to.
pub type Respond = Arc<dyn Fn(&str, &Value, &Sender) -> Answer + Send + Sync>;

/// Starts a fake server on a thread and returns the transport the host uses to reach it.
pub fn fake_transport(respond: Respond) -> Transport {
    let (client_in, server_out) = std::io::pipe().expect("pipe");
    let (server_in, client_out) = std::io::pipe().expect("pipe");
    let out = Arc::new(Mutex::new(server_out));
    thread::spawn(move || {
        let mut reader = BufReader::new(server_in);
        while let Ok(Some(message)) = read_frame(&mut reader) {
            let method = message
                .get("method")
                .and_then(Value::as_str)
                .unwrap_or_default()
                .to_string();
            let params = message.get("params").cloned().unwrap_or(Value::Null);
            if method == "exit" {
                break;
            }
            let writer = Arc::clone(&out);
            let send = move |value: Value| {
                let mut stream = writer
                    .lock()
                    .unwrap_or_else(|poisoned| poisoned.into_inner());
                let _ = stream.write_all(&encode(&value));
                let _ = stream.flush();
            };
            let answer = respond(&method, &params, &send);
            if let Answer::Exit = answer {
                break;
            }
            let Some(id) = message.get("id").cloned() else {
                continue;
            };
            match answer {
                Answer::Result(result) => {
                    send(serde_json::json!({ "jsonrpc": "2.0", "id": id, "result": result }))
                }
                Answer::Error(code, text) => send(
                    serde_json::json!({ "jsonrpc": "2.0", "id": id, "error": { "code": code, "message": text } }),
                ),
                Answer::Silent | Answer::Exit => {}
            }
        }
    });
    Transport {
        pid: None,
        input: Box::new(client_in),
        output: Box::new(client_out),
        kill: Box::new(|| {}),
        stderr: Arc::new(Mutex::new(String::new())),
    }
}

/// A launcher that starts a fake server for every launch and counts the launches.
pub struct FakeLauncher {
    pub respond: Respond,
    pub launches: Arc<AtomicUsize>,
    pub fail: Option<String>,
}

impl FakeLauncher {
    pub fn new(respond: Respond) -> FakeLauncher {
        FakeLauncher {
            respond,
            launches: Arc::new(AtomicUsize::new(0)),
            fail: None,
        }
    }
}

impl Launcher for FakeLauncher {
    fn launch(&self, _spec: &ServerSpec) -> Result<Transport, String> {
        self.launches.fetch_add(1, Ordering::SeqCst);
        match &self.fail {
            Some(message) => Err(message.clone()),
            None => Ok(fake_transport(Arc::clone(&self.respond))),
        }
    }
}

/// A spec for a fake server in a folder, with the given key.
pub fn spec(key: &str, language: Language, root: &Path) -> ServerSpec {
    ServerSpec::new(
        key,
        language,
        "fake-language-server",
        "fake",
        Vec::new(),
        root.to_path_buf(),
    )
}

/// A respond closure that answers every request with `value` and nothing else.
pub fn always(value: Value) -> Respond {
    Arc::new(move |method, _params, _send| match method {
        "initialize" => {
            Answer::Result(serde_json::json!({ "capabilities": { "textDocumentSync": 2 } }))
        }
        "shutdown" => Answer::Result(Value::Null),
        _ => Answer::Result(value.clone()),
    })
}

/// Detection that finds exactly the tools it is given and nothing else.
#[derive(Default)]
pub struct FakeDeps {
    pub tools: Vec<&'static str>,
}

impl dawsha_lsp::servers::DetectDeps for FakeDeps {
    fn find_executable(&self, name: &str) -> Option<PathBuf> {
        self.tools
            .contains(&name)
            .then(|| PathBuf::from(format!("/tools/{name}")))
    }
    fn can_install_csharp(&self) -> bool {
        false
    }
    fn bundled_typescript(&self) -> Option<dawsha_lsp::servers::Bundled> {
        None
    }
    fn exists(&self, _path: &Path) -> bool {
        false
    }
    fn workspace_typescript_approved(&self, _folder: &Path, _tsserver: &Path) -> bool {
        false
    }
    fn solution_for(&self, _folder: &Path, _file: &Path) -> Option<PathBuf> {
        None
    }
    fn node(&self) -> Option<dawsha_lsp::servers::NodeCommand> {
        None
    }
    fn log_directory(&self, root: &Path) -> PathBuf {
        root.join("logs")
    }
}
