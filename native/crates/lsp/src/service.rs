//! The language service: checks what the editor asks, picks the server for each file, and relays to the host.
//! It is the only place that knows which open document belongs to which server.

use crate::csharp::{find_dotnet, install_csharp_ls, InstallResult};
use crate::host::{Failure, Host, HostOptions, Outcome, TempDoc};
use crate::launch::Launcher;
use crate::servers::{detect_server, DetectDeps, Detection};
use crate::service_routes::{
    doc_key, failure, lock, on_host_event, relative_to_project, remember, state_key, uri_key, Doc,
    KeyInfo, Routes, Shared,
};

use crate::text::apply_content_changes;
use crate::text::root_uri;
use crate::types::{language_id_for, ContentChange, Language, ServerState};

use dawsha_workspace::{read_project_file, resolve_project_file};
use serde_json::{Map, Value};

use std::path::{Path, PathBuf};
use std::sync::mpsc::{channel, Receiver};
use std::sync::{Arc, Mutex};
use std::time::{Duration, Instant};

/// The most UTF-16 units of a document that are sent to a server.
pub const MAX_DOCUMENT_CHARS: usize = 2 * 1024 * 1024;
const CANCEL_MEMORY: Duration = Duration::from_secs(5);
const WORKSPACE_METHODS: [&str; 6] = [
    "workspace/symbol",
    "workspace/executeCommand",
    "completionItem/resolve",
    "codeAction/resolve",
    "callHierarchy/incomingCalls",
    "callHierarchy/outgoingCalls",
];
/// The requests the editor may send to a server.
pub const REQUEST_METHODS: [&str; 24] = [
    "textDocument/completion",
    "completionItem/resolve",
    "textDocument/hover",
    "textDocument/signatureHelp",
    "textDocument/definition",
    "textDocument/typeDefinition",
    "textDocument/implementation",
    "textDocument/references",
    "textDocument/documentHighlight",
    "textDocument/documentSymbol",
    "textDocument/prepareRename",
    "textDocument/rename",
    "textDocument/codeAction",
    "codeAction/resolve",
    "textDocument/formatting",
    "textDocument/rangeFormatting",
    "textDocument/semanticTokens/full",
    "textDocument/semanticTokens/range",
    "textDocument/foldingRange",
    "textDocument/prepareCallHierarchy",
    "callHierarchy/incomingCalls",
    "callHierarchy/outgoingCalls",
    "workspace/symbol",
    "workspace/executeCommand",
];

/// What a server's state is for one project and language, as the editor shows it.
#[derive(Debug, Clone, PartialEq)]
pub struct LspState {
    pub language: Language,
    pub state: ServerState,
    pub server: Option<String>,
    pub message: Option<String>,
    pub can_install: Option<bool>,
}

/// A state change for a project.
#[derive(Debug, Clone, PartialEq)]
pub struct StateEvent {
    pub folder: String,
    pub state: LspState,
}

/// Diagnostics for one document of a project.
#[derive(Debug, Clone, PartialEq)]
pub struct DiagnosticsEvent {
    pub folder: String,
    /// Project-relative path with forward slashes.
    pub path: String,
    pub diagnostics: Vec<Value>,
}

/// Where the service reports to the editor.
pub trait ServiceSink: Send + Sync {
    fn diagnostics(&self, event: DiagnosticsEvent);
    fn state(&self, event: StateEvent);
}

/// The language service for every project folder. Its calls may come from any thread.
pub struct LspService {
    host: Host,
    shared: Arc<Shared>,
}

impl LspService {
    /// A service that starts servers with `launcher`, chooses them with `detect`, and reports to `sink`.
    pub fn new(
        options: HostOptions,
        launcher: Arc<dyn Launcher>,
        detect: Arc<dyn DetectDeps>,
        sink: Arc<dyn ServiceSink>,
    ) -> LspService {
        let shared = Arc::new(Shared {
            routes: Mutex::new(Routes::default()),
            detect,
            sink,
            subscribers: Mutex::new(Vec::new()),
        });
        let events = Arc::clone(&shared);
        let host = Host::new(
            options,
            launcher,
            Arc::new(move |event| on_host_event(&events, event)),
        );
        LspService { host, shared }
    }

    fn detection(&self, language: Language, folder: &str, full: &Path) -> Detection {
        let parent = if language == Language::CSharp {
            full.parent()
                .map(|dir| dir.to_string_lossy().into_owned())
                .unwrap_or_default()
        } else {
            String::new()
        };
        let slot = format!("{}\0{folder}\0{parent}", language.as_str());
        if let Some(found) = lock(&self.shared.routes).detections.get(&slot) {
            return found.clone();
        }
        let found = detect_server(
            language,
            Path::new(folder),
            full,
            self.shared.detect.as_ref(),
        );
        lock(&self.shared.routes)
            .detections
            .insert(slot, found.clone());
        found
    }

    fn missing(
        &self,
        folder: &str,
        language: Language,
        message: &str,
        can_install: bool,
    ) -> LspState {
        let state = LspState {
            language,
            state: ServerState::Missing,
            server: None,
            message: Some(message.to_string()),
            can_install: Some(can_install),
        };
        remember(&self.shared, folder, language, state)
    }

    fn stored(&self, folder: &str, language: Language) -> Option<LspState> {
        lock(&self.shared.routes)
            .states
            .get(&state_key(folder, language))
            .cloned()
    }

    /// Records an open document and its server, then starts the server. Returns the server's state for the editor.
    pub fn open(&self, folder: &str, path: &str, version: i64, text: String) -> Option<LspState> {
        let language = Language::for_path(path)?;
        if text.encode_utf16().count() > MAX_DOCUMENT_CHARS {
            return None;
        }
        let full = resolve_project_file(folder, path).ok()?.full;
        let found = self.detection(language, folder, &full);
        let uri = root_uri(&full);
        let key = doc_key(folder, path);
        let mut doc = Doc {
            folder: folder.to_string(),
            rel: path.to_string(),
            full,
            uri: uri.clone(),
            language,
            version,
            spec: None,
            text: Some(text.clone()),
        };
        let spec = match found {
            Detection::Missing {
                can_install,
                message,
                ..
            } => {
                lock(&self.shared.routes).docs.insert(key, doc);
                return Some(self.missing(folder, language, &message, can_install));
            }
            Detection::Ok(spec) => *spec,
        };
        doc.spec = Some(spec.clone());
        {
            let mut routes = lock(&self.shared.routes);
            routes.keys.insert(
                spec.id.clone(),
                KeyInfo {
                    folder: folder.to_string(),
                    language,
                    label: spec.label.clone(),
                },
            );
            routes.by_uri.insert(uri_key(&spec.id, &uri), key.clone());
            routes.docs.insert(key, doc);
        }
        self.host
            .open(&spec, &uri, language_id_for(path), version, text);
        let known = self.stored(folder, language);
        Some(known.unwrap_or_else(|| {
            remember(
                &self.shared,
                folder,
                language,
                LspState {
                    language,
                    state: ServerState::Starting,
                    server: Some(spec.label.clone()),
                    message: None,
                    can_install: None,
                },
            )
        }))
    }

    /// Starts the server for a file without a document, and returns its state.
    pub fn ensure(&self, folder: &str, path: &str) -> Option<LspState> {
        let language = Language::for_path(path)?;
        let full = resolve_project_file(folder, path).ok()?.full;
        match self.detection(language, folder, &full) {
            Detection::Missing {
                can_install,
                message,
                ..
            } => Some(self.missing(folder, language, &message, can_install)),
            Detection::Ok(spec) => {
                lock(&self.shared.routes).keys.insert(
                    spec.id.clone(),
                    KeyInfo {
                        folder: folder.to_string(),
                        language,
                        label: spec.label.clone(),
                    },
                );
                self.host.ensure(&spec);
                Some(self.stored(folder, language).unwrap_or_else(|| {
                    remember(
                        &self.shared,
                        folder,
                        language,
                        LspState {
                            language,
                            state: ServerState::Starting,
                            server: Some(spec.label.clone()),
                            message: None,
                            can_install: None,
                        },
                    )
                }))
            }
        }
    }

    /// Applies edits to an open document and sends them to its server.
    pub fn change(&self, folder: &str, path: &str, version: i64, changes: &[ContentChange]) {
        let key = doc_key(folder, path);
        let target = {
            let mut routes = lock(&self.shared.routes);
            let Some(doc) = routes.docs.get_mut(&key) else {
                return;
            };
            doc.version = version;
            let next = doc
                .text
                .as_ref()
                .map(|text| apply_content_changes(text, changes));
            if next.is_some() {
                doc.text = next;
            }
            doc.spec
                .as_ref()
                .map(|spec| (spec.id.clone(), doc.uri.clone()))
        };
        if let Some((id, uri)) = target {
            let _ = self.host.change(&id, &uri, version, changes);
        }
    }

    /// Closes an open document and tells its server.
    pub fn close(&self, folder: &str, path: &str) {
        let key = doc_key(folder, path);
        let target = {
            let mut routes = lock(&self.shared.routes);
            let Some(doc) = routes.docs.remove(&key) else {
                return;
            };
            doc.spec.map(|spec| {
                routes.by_uri.remove(&uri_key(&spec.id, &doc.uri));
                (spec.id, doc.uri)
            })
        };
        if let Some((id, uri)) = target {
            self.host.close(&id, &uri);
        }
    }

    /// Sends a request about an open or unopened file and waits for its answer. `request_id` lets the caller cancel it.
    pub fn request(
        &self,
        folder: &str,
        path: &str,
        method: &str,
        params: Value,
        request_id: u64,
    ) -> Outcome {
        self.run(
            folder,
            path,
            method,
            params,
            RunOptions {
                request_id: Some(request_id),
                text: None,
                timeout: None,
            },
        )
    }

    /// Asks about a file for code navigation, whether or not the editor has it open. `text` is what to open it with when it is not.
    pub fn ask(
        &self,
        folder: &str,
        rel: &str,
        method: &str,
        params: Value,
        text: Option<String>,
        timeout: Option<Duration>,
    ) -> Outcome {
        self.run(
            folder,
            rel,
            method,
            params,
            RunOptions {
                request_id: None,
                text,
                timeout,
            },
        )
    }

    /// Asks about a file for code navigation with a caller-owned id that can be cancelled.
    pub fn ask_cancellable(
        &self,
        folder: &str,
        rel: &str,
        method: &str,
        params: Value,
        text: Option<String>,
        request_id: u64,
    ) -> Outcome {
        self.run(
            folder,
            rel,
            method,
            params,
            RunOptions {
                request_id: Some(request_id),
                text,
                timeout: None,
            },
        )
    }

    fn run(
        &self,
        folder: &str,
        rel: &str,
        method: &str,
        params: Value,
        options: RunOptions,
    ) -> Outcome {
        let RunOptions {
            request_id,
            text,
            timeout,
        } = options;
        if !REQUEST_METHODS.contains(&method) {
            return Err(failure("This language request is not supported."));
        }
        let language = Language::for_path(rel)
            .ok_or_else(|| failure("No language server serves this file."))?;
        let key = doc_key(folder, rel);
        let known = lock(&self.shared.routes).docs.get(&key).cloned();
        let (full, uri, known_spec) = match &known {
            Some(doc) => (doc.full.clone(), doc.uri.clone(), doc.spec.clone()),
            None => {
                let full = resolve_project_file(folder, rel)
                    .map_err(|error| failure(&error.message))?
                    .full;
                let uri = root_uri(&full);
                (full, uri, None)
            }
        };
        let spec = match known_spec {
            Some(spec) => spec,
            None => match self.detection(language, folder, &full) {
                Detection::Ok(spec) => {
                    let spec = *spec;
                    lock(&self.shared.routes).keys.insert(
                        spec.id.clone(),
                        KeyInfo {
                            folder: folder.to_string(),
                            language,
                            label: spec.label.clone(),
                        },
                    );
                    spec
                }
                Detection::Missing {
                    can_install,
                    message,
                    ..
                } => {
                    self.missing(folder, language, &message, can_install);
                    return Err(failure(&message));
                }
            },
        };
        let workspace_wide = WORKSPACE_METHODS.contains(&method);
        let temp = if !workspace_wide && known.is_none() {
            let body = text.or_else(|| read_text(folder, rel));
            match body {
                Some(body) if body.encode_utf16().count() <= MAX_DOCUMENT_CHARS => Some(TempDoc {
                    uri: uri.clone(),
                    language_id: language_id_for(rel).to_string(),
                    text: body,
                }),
                _ => return Err(failure("Cannot read this file as text.")),
            }
        } else {
            None
        };
        let body = if workspace_wide {
            params
        } else {
            let mut map = match params {
                Value::Object(map) => map,
                _ => Map::new(),
            };
            map.insert(
                "textDocument".to_string(),
                serde_json::json!({ "uri": uri }),
            );
            Value::Object(map)
        };
        let token = {
            let mut routes = lock(&self.shared.routes);
            routes.next_token += 1;
            let token = routes.next_token;
            if let Some(id) = request_id {
                let early = routes
                    .cancelled
                    .remove(&id)
                    .is_some_and(|at| at.elapsed() < CANCEL_MEMORY);
                if early {
                    return Err(Failure {
                        message: "The request was cancelled.".to_string(),
                        cancelled: true,
                    });
                }
                routes.inflight.insert(id, token);
            }
            token
        };
        let outcome = self.host.request(token, &spec, method, body, timeout, temp);
        if let Some(id) = request_id {
            lock(&self.shared.routes).inflight.remove(&id);
        }
        outcome
    }

    /// Cancels a request by the id the caller chose. One not yet sent is refused when it goes out.
    pub fn cancel(&self, request_id: u64) {
        let token = lock(&self.shared.routes).inflight.get(&request_id).copied();
        match token {
            Some(token) => self.host.cancel(token),
            None => {
                let mut routes = lock(&self.shared.routes);
                routes
                    .cancelled
                    .retain(|_, at| at.elapsed() < CANCEL_MEMORY);
                routes.cancelled.insert(request_id, Instant::now());
            }
        }
    }

    /// The state of the server for a file, starting from what is known and, failing that, what it would be.
    pub fn state(&self, folder: &str, path: &str) -> Option<LspState> {
        let language = Language::for_path(path)?;
        if let Some(known) = self.stored(folder, language) {
            return Some(known);
        }
        let full = resolve_project_file(folder, path).ok()?.full;
        Some(match self.detection(language, folder, &full) {
            Detection::Ok(spec) => LspState {
                language,
                state: ServerState::Idle,
                server: Some(spec.label),
                message: None,
                can_install: None,
            },
            Detection::Missing {
                message,
                can_install,
                ..
            } => LspState {
                language,
                state: ServerState::Missing,
                server: None,
                message: Some(message),
                can_install: Some(can_install),
            },
        })
    }

    /// The last state reported for a project and language, if any.
    pub fn state_of(&self, folder: &str, language: Language) -> Option<LspState> {
        self.stored(folder, language)
    }

    /// Stops the server for a file's language and starts it again. Documents it had are opened again.
    pub fn restart(&self, folder: &str, path: &str) -> Option<LspState> {
        let language = Language::for_path(path)?;
        let prefix = format!("{}\0{folder}\0", language.as_str());
        lock(&self.shared.routes)
            .detections
            .retain(|slot, _| !slot.starts_with(&prefix));
        let fresh = resolve_project_file(folder, path)
            .ok()
            .map(|target| self.detection(language, folder, &target.full));
        let keys: Vec<String> = lock(&self.shared.routes)
            .keys
            .iter()
            .filter(|(_, info)| info.folder == folder && info.language == language)
            .map(|(key, _)| key.clone())
            .collect();
        for key in keys {
            match &fresh {
                Some(Detection::Ok(spec)) if spec.id == key => {
                    self.host.restart(&key, Some((**spec).clone()))
                }
                _ => self.host.stop(&key),
            }
        }
        self.reopen_missing(language);
        self.ensure(folder, path)
    }

    /// Installs csharp-ls. On success the C# servers are chosen again and documents that had no server get one.
    pub fn install_csharp(&self) -> InstallResult {
        let result = install_csharp_ls(find_dotnet().as_deref());
        if result == InstallResult::Ok {
            lock(&self.shared.routes)
                .detections
                .retain(|slot, _| !slot.starts_with("csharp\0"));
            self.reopen_missing(Language::CSharp);
        }
        result
    }

    fn reopen_missing(&self, language: Language) {
        let candidates: Vec<(String, String, PathBuf, i64, String)> = lock(&self.shared.routes)
            .docs
            .values()
            .filter(|doc| doc.language == language && doc.spec.is_none())
            .filter_map(|doc| {
                doc.text.clone().map(|text| {
                    (
                        doc.folder.clone(),
                        doc.rel.clone(),
                        doc.full.clone(),
                        doc.version,
                        text,
                    )
                })
            })
            .collect();
        for (folder, rel, full, version, text) in candidates {
            if matches!(
                self.detection(language, &folder, &full),
                Detection::Missing { .. }
            ) {
                continue;
            }
            lock(&self.shared.routes)
                .docs
                .remove(&doc_key(&folder, &rel));
            self.open(&folder, &rel, version, text);
        }
    }

    /// A receiver for every state change from now on.
    pub fn subscribe(&self) -> Receiver<StateEvent> {
        let (sender, receiver) = channel();
        lock(&self.shared.subscribers).push(sender);
        receiver
    }

    /// Stops every server and forgets every document.
    pub fn shutdown(&self) {
        self.host.shutdown();
        let mut routes = lock(&self.shared.routes);
        routes.docs.clear();
        routes.by_uri.clear();
        routes.keys.clear();
        routes.states.clear();
    }

    /// The path of a project file relative to its repository root, for the editor's requests.
    pub fn relative(&self, folder: &str, full: &Path) -> Option<String> {
        relative_to_project(folder, full)
    }
}

fn read_text(folder: &str, rel: &str) -> Option<String> {
    read_project_file(folder, rel)
        .ok()
        .and_then(|read| read.text)
}

struct RunOptions {
    request_id: Option<u64>,
    text: Option<String>,
    timeout: Option<Duration>,
}
