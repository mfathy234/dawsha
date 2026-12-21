//! The state of each language server the host runs: its documents, progress and requests. Start, stop and incoming messages live in their own modules.

use crate::launch::Launcher;
use crate::rpc::Rpc;
use crate::spec::ServerSpec;
use crate::text::normalize_uri;
use crate::types::ServerState;
use serde_json::{json, Value};
use std::collections::{HashMap, HashSet};
use std::path::Path;
use std::sync::{Arc, Mutex, MutexGuard};
use std::time::{Duration, Instant};

/// How long a server may take to report that its load has finished before it counts as ready.
pub const LOAD_GRACE: Duration = Duration::from_secs(10);
/// The most diagnostics kept for one document.
pub const MAX_DIAGNOSTICS: usize = 500;
/// The window in which repeated crashes are counted.
pub const CRASH_WINDOW: Duration = Duration::from_secs(60);
/// Crashes allowed inside the window before a server stays in Error.
pub const MAX_CRASHES: usize = 3;

/// Something the host tells its owner: a server's diagnostics, or a change of a server's state.
#[derive(Debug, Clone, PartialEq)]
pub enum HostEvent {
    Diagnostics {
        key: String,
        uri: String,
        diagnostics: Vec<Value>,
    },
    State {
        key: String,
        state: ServerState,
        message: Option<String>,
    },
}

/// The callback that receives host events. It must not call back into the host synchronously.
pub type Emit = Arc<dyn Fn(HostEvent) + Send + Sync>;

/// A notification to send to a server (method and params).
pub type Notice = (String, Value);
/// Events to emit and notifications to send, produced under a lock and acted on after it.
pub type Effects = (Vec<HostEvent>, Vec<Notice>);

/// A document the host keeps for a server.
#[derive(Debug, Clone, PartialEq)]
pub struct Doc {
    pub uri: String,
    pub language_id: String,
    pub version: i64,
    pub text: String,
    pub open: bool,
    /// Borrowed uses that still need the document open.
    pub refs: usize,
}

/// Everything the host knows about one server.
pub struct Core {
    pub spec: ServerSpec,
    pub state: ServerState,
    pub message: Option<String>,
    pub docs: HashMap<String, Doc>,
    pub rpc: Option<Rpc>,
    pub kill: Option<Box<dyn FnOnce() + Send>>,
    pub stderr: Option<Arc<Mutex<String>>>,
    pub generation: u64,
    pub sync: u8,
    pub warmed: bool,
    pub saw_progress: bool,
    pub progress: Vec<(String, String)>,
    pub requests: HashMap<u64, i64>,
    pub cancelled: HashSet<u64>,
    pub temp_locks: HashMap<String, Arc<Mutex<()>>>,
    pub crashes: Vec<Instant>,
    pub last_used: Instant,
}

/// One server's slot: its state, and a lock that serialises starts.
pub struct Entry {
    pub core: Mutex<Core>,
    pub start_lock: Mutex<()>,
}

/// The host's shared parts, held by every server thread.
pub struct HostShared {
    pub options: HostOptions,
    pub launcher: Arc<dyn Launcher>,
    pub emit: Emit,
    pub entries: Mutex<HashMap<String, Arc<Entry>>>,
    pub owners: Mutex<HashMap<u64, Arc<Entry>>>,
}

/// Limits for the host, so tests can shorten them.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct HostOptions {
    pub idle: Duration,
    pub max_per_language: usize,
    pub request: Duration,
    pub start: Duration,
    pub stop: Duration,
}

impl Default for HostOptions {
    fn default() -> Self {
        HostOptions {
            idle: Duration::from_secs(10 * 60),
            max_per_language: 2,
            request: Duration::from_secs(30),
            start: Duration::from_secs(120),
            stop: Duration::from_secs(1),
        }
    }
}

/// Locks a mutex, recovering the data if another thread panicked while holding it.
pub fn lock<T>(mutex: &Mutex<T>) -> MutexGuard<'_, T> {
    mutex
        .lock()
        .unwrap_or_else(|poisoned| poisoned.into_inner())
}

impl Core {
    /// A core for a server that has not started, with no documents.
    pub fn new(spec: ServerSpec) -> Core {
        Core {
            spec,
            state: ServerState::Idle,
            message: None,
            docs: HashMap::new(),
            rpc: None,
            kill: None,
            stderr: None,
            generation: 0,
            sync: 2,
            warmed: false,
            saw_progress: false,
            progress: Vec::new(),
            requests: HashMap::new(),
            cancelled: HashSet::new(),
            temp_locks: HashMap::new(),
            crashes: Vec::new(),
            last_used: Instant::now(),
        }
    }

    /// Sets the state and message; an unchanged pair produces no event.
    pub fn set_state(&mut self, state: ServerState, message: Option<String>) -> Option<HostEvent> {
        if self.state == state && self.message == message {
            return None;
        }
        self.state = state;
        self.message = message.clone();
        Some(HostEvent::State {
            key: self.spec.id.clone(),
            state,
            message,
        })
    }

    fn is_ready_or_loading(&self) -> bool {
        matches!(self.state, ServerState::Ready | ServerState::Loading)
    }

    /// Whether the server is running and past its start-up, so documents can be sent to it now.
    pub fn is_connected(&self) -> bool {
        self.rpc.is_some()
    }

    /// Whether the server has crashed too often to be started again until it is restarted.
    pub fn is_blocked(&self) -> bool {
        self.crashes.len() >= MAX_CRASHES && self.state == ServerState::Error
    }

    /// Opens or updates a document. Returns the didOpen or didChange to send, when the server is ready for it.
    pub fn open_doc(
        &mut self,
        uri: &str,
        language_id: &str,
        version: i64,
        text: String,
        permanent: bool,
    ) -> Vec<Notice> {
        let key = normalize_uri(uri);
        let connected = self.is_connected();
        let ready = connected && self.is_ready_or_loading();
        let sync = self.sync;
        if let Some(existing) = self.docs.get_mut(&key) {
            if permanent {
                let changed = existing.text != text;
                existing.version = version;
                existing.text = text;
                existing.open = true;
                if changed && connected && sync != 0 {
                    return vec![(
                        "textDocument/didChange".to_string(),
                        json!({ "textDocument": { "uri": uri, "version": version }, "contentChanges": [{ "text": existing.text }] }),
                    )];
                }
            } else {
                existing.refs += 1;
            }
            return Vec::new();
        }
        let doc = Doc {
            uri: uri.to_string(),
            language_id: language_id.to_string(),
            version,
            text,
            open: permanent,
            refs: if permanent { 0 } else { 1 },
        };
        let notice = ready.then(|| did_open(&doc));
        self.docs.insert(key, doc);
        notice.into_iter().collect()
    }

    /// Closes a document, or only drops one borrowed use of it. Returns the didClose to send and the empty diagnostics to show.
    pub fn close_doc(&mut self, uri: &str) -> Effects {
        let key = normalize_uri(uri);
        match self.docs.get_mut(&key) {
            None => return (Vec::new(), Vec::new()),
            Some(doc) if doc.refs > 0 => {
                doc.open = false;
                return (Vec::new(), Vec::new());
            }
            Some(_) => {}
        }
        let Some(doc) = self.docs.remove(&key) else {
            return (Vec::new(), Vec::new());
        };
        let notices = if self.is_connected() {
            vec![(
                "textDocument/didClose".to_string(),
                json!({ "textDocument": { "uri": doc.uri } }),
            )]
        } else {
            Vec::new()
        };
        let event = HostEvent::Diagnostics {
            key: self.spec.id.clone(),
            uri: doc.uri,
            diagnostics: Vec::new(),
        };
        (vec![event], notices)
    }

    /// Sends every open document again after the project load, for servers that drop documents opened during it.
    pub fn reopen_docs(&self) -> Vec<Notice> {
        if !self.spec.reopen_after_load || !self.is_connected() {
            return Vec::new();
        }
        let mut notices = Vec::new();
        for doc in self.docs.values() {
            notices.push((
                "textDocument/didClose".to_string(),
                json!({ "textDocument": { "uri": doc.uri } }),
            ));
            notices.push(did_open(doc));
        }
        notices
    }

    /// Shows Loading while the project loads (its progress), and Ready once the progress is over.
    pub fn update_loading(&mut self) -> Effects {
        if !self.is_ready_or_loading() || self.warmed {
            return (Vec::new(), Vec::new());
        }
        if let Some((_, message)) = self.progress.first().cloned() {
            return (
                self.set_state(ServerState::Loading, Some(message))
                    .into_iter()
                    .collect(),
                Vec::new(),
            );
        }
        if self.saw_progress {
            self.warmed = true;
            let notices = self.reopen_docs();
            return (
                self.set_state(ServerState::Ready, None)
                    .into_iter()
                    .collect(),
                notices,
            );
        }
        (Vec::new(), Vec::new())
    }

    /// Enters Loading after the handshake. Returns whether a grace timer must end the load when no progress comes.
    pub fn await_load(&mut self) -> (Effects, bool) {
        if self.saw_progress && self.progress.is_empty() {
            self.warmed = true;
            let notices = self.reopen_docs();
            return (
                (
                    self.set_state(ServerState::Ready, None)
                        .into_iter()
                        .collect(),
                    notices,
                ),
                false,
            );
        }
        let message = self
            .progress
            .first()
            .map(|(_, text)| text.clone())
            .unwrap_or_else(|| "Loading project".to_string());
        (
            (
                self.set_state(ServerState::Loading, Some(message))
                    .into_iter()
                    .collect(),
                Vec::new(),
            ),
            true,
        )
    }
}

/// The didOpen notification for a document.
pub fn did_open(doc: &Doc) -> Notice {
    (
        "textDocument/didOpen".to_string(),
        json!({ "textDocument": { "uri": doc.uri, "languageId": doc.language_id, "version": doc.version, "text": doc.text } }),
    )
}

/// Sends each event to the owner, in order.
pub fn emit_all(emit: &Emit, events: Vec<HostEvent>) {
    for event in events {
        emit(event);
    }
}

/// Sends each notification to the server, if it is connected.
pub fn send_all(rpc: Option<&Rpc>, notices: Vec<Notice>) {
    if let Some(rpc) = rpc {
        for (method, params) in notices {
            let _ = rpc.notify(&method, params);
        }
    }
}

/// The last folder name of a project path, used as a label.
pub fn root_name(path: &Path) -> String {
    path.file_name()
        .map(|name| name.to_string_lossy().into_owned())
        .filter(|name| !name.is_empty())
        .unwrap_or_else(|| "Project".to_string())
}

/// The entry for a server key, created on first use; its spec is replaced by the one given.
pub fn entry_for(shared: &HostShared, spec: &ServerSpec) -> Arc<Entry> {
    let mut entries = lock(&shared.entries);
    if let Some(entry) = entries.get(&spec.id) {
        lock(&entry.core).spec = spec.clone();
        return Arc::clone(entry);
    }
    let entry = Arc::new(Entry {
        core: Mutex::new(Core::new(spec.clone())),
        start_lock: Mutex::new(()),
    });
    entries.insert(spec.id.clone(), Arc::clone(&entry));
    entry
}

/// The entry for a server key, if one exists.
pub fn existing(shared: &HostShared, key: &str) -> Option<Arc<Entry>> {
    lock(&shared.entries).get(key).cloned()
}
