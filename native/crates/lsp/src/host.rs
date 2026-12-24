//! The language host: runs the language servers, keeps their documents in step with the editor, and answers requests with a time limit and cancellation.

use crate::host_start::{start, start_in_background, teardown};
use crate::host_state::{emit_all, entry_for, existing, lock, send_all, Emit, Entry, HostShared};
use crate::launch::Launcher;
use crate::limits::{cap_reply, MAX_MESSAGE_BYTES};
use crate::rpc::{wait_for, Rpc};
use crate::spec::ServerSpec;
use crate::text::{apply_content_changes, normalize_uri};
use crate::types::{ContentChange, ServerState};
use serde_json::{json, Value};
use std::collections::HashMap;
use std::sync::{Arc, Mutex};
use std::time::{Duration, Instant};

pub use crate::host_state::{HostEvent, HostOptions};

/// A successful answer: the result, and whether the reply was cut to fit.
#[derive(Debug, Clone, PartialEq)]
pub struct Answer {
    pub result: Value,
    pub truncated: bool,
}

/// A failed answer: the message for the user, and whether it was a cancellation.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Failure {
    pub message: String,
    pub cancelled: bool,
}

/// The result of a host request: an answer, or a failure that says whether it was cancelled.
pub type Outcome = Result<Answer, Failure>;

/// A document opened only for one request, when the editor does not have it open.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct TempDoc {
    pub uri: String,
    pub language_id: String,
    pub text: String,
}

fn failure(message: &str) -> Failure {
    Failure {
        message: message.to_string(),
        cancelled: false,
    }
}

fn cancelled_failure() -> Failure {
    Failure {
        message: "The request was cancelled.".to_string(),
        cancelled: true,
    }
}

/// Runs language servers on demand and talks to them. Calls may come from any thread.
pub struct Host {
    shared: Arc<HostShared>,
}

impl Host {
    /// A host that starts servers with `launcher` and reports events to `emit`.
    pub fn new(options: HostOptions, launcher: Arc<dyn Launcher>, emit: Emit) -> Host {
        Host {
            shared: Arc::new(HostShared {
                options,
                launcher,
                emit,
                entries: Mutex::new(HashMap::new()),
                owners: Mutex::new(HashMap::new()),
            }),
        }
    }

    /// Opens a document for a server and starts the server if it is not running. Returns the server's state now.
    pub fn open(
        &self,
        spec: &ServerSpec,
        uri: &str,
        language_id: &str,
        version: i64,
        text: String,
    ) -> ServerState {
        let entry = entry_for(&self.shared, spec);
        let (state, rpc, notices, start_now) = {
            let mut core = lock(&entry.core);
            core.last_used = Instant::now();
            let notices = core.open_doc(uri, language_id, version, text, true);
            (
                core.state,
                core.rpc.clone(),
                notices,
                !core.is_connected() && !core.is_blocked(),
            )
        };
        send_all(rpc.as_ref(), notices);
        if start_now {
            start_in_background(&self.shared, &entry);
        }
        state
    }

    /// Starts a server if it is not running, without waiting for it. Returns its state now.
    pub fn ensure(&self, spec: &ServerSpec) -> ServerState {
        let entry = entry_for(&self.shared, spec);
        let (state, start_now) = {
            let mut core = lock(&entry.core);
            core.last_used = Instant::now();
            (core.state, !core.is_connected() && !core.is_blocked())
        };
        if start_now {
            start_in_background(&self.shared, &entry);
        }
        state
    }

    /// Applies edits to an open document and sends them on to the server when it takes them.
    pub fn change(
        &self,
        key: &str,
        uri: &str,
        version: i64,
        changes: &[ContentChange],
    ) -> Result<(), String> {
        let entry =
            existing(&self.shared, key).ok_or_else(|| "The document is not open.".to_string())?;
        let (rpc, notices) = {
            let mut guard = lock(&entry.core);
            let core = &mut *guard;
            let doc = core
                .docs
                .get_mut(&normalize_uri(uri))
                .ok_or_else(|| "The document is not open.".to_string())?;
            let next = apply_content_changes(&doc.text, changes);
            doc.text = next;
            doc.version = version;
            let sync = core.sync;
            let ready = matches!(core.state, ServerState::Ready | ServerState::Loading);
            let notices = if core.rpc.is_some() && sync != 0 && ready {
                let contents: Vec<Value> = if sync == 2 {
                    changes.iter().map(ContentChange::to_json).collect()
                } else {
                    vec![json!({ "text": doc.text })]
                };
                vec![(
                    "textDocument/didChange".to_string(),
                    json!({ "textDocument": { "uri": uri, "version": version }, "contentChanges": contents }),
                )]
            } else {
                Vec::new()
            };
            core.last_used = Instant::now();
            (core.rpc.clone(), notices)
        };
        send_all(rpc.as_ref(), notices);
        Ok(())
    }

    /// Closes a document for a server. Diagnostics for it are cleared.
    pub fn close(&self, key: &str, uri: &str) {
        let Some(entry) = existing(&self.shared, key) else {
            return;
        };
        let (events, notices, rpc) = {
            let mut core = lock(&entry.core);
            core.last_used = Instant::now();
            let (events, notices) = core.close_doc(uri);
            (events, notices, core.rpc.clone())
        };
        emit_all(&self.shared.emit, events);
        send_all(rpc.as_ref(), notices);
    }

    /// Sends one request and waits for its answer. `token` identifies it for `cancel`; `timeout` defaults to the host's limit.
    pub fn request(
        &self,
        token: u64,
        spec: &ServerSpec,
        method: &str,
        params: Value,
        timeout: Option<Duration>,
        temp: Option<TempDoc>,
    ) -> Outcome {
        let entry = entry_for(&self.shared, spec);
        {
            let mut core = lock(&entry.core);
            if core.is_blocked() {
                return Err(failure("The language server is not running."));
            }
            core.last_used = Instant::now();
        }
        lock(&self.shared.owners).insert(token, Arc::clone(&entry));
        let outcome = run(&self.shared, &entry, token, method, params, timeout, temp);
        lock(&self.shared.owners).remove(&token);
        outcome
    }

    /// Cancels a request by its token. A request not yet sent is cancelled before it goes out.
    pub fn cancel(&self, token: u64) {
        let owner = lock(&self.shared.owners).get(&token).cloned();
        let Some(entry) = owner else {
            return;
        };
        let target = {
            let mut core = lock(&entry.core);
            match core.requests.get(&token).copied() {
                Some(id) => core.rpc.clone().map(|rpc| (rpc, id)),
                None => {
                    core.cancelled.insert(token);
                    None
                }
            }
        };
        if let Some((rpc, id)) = target {
            rpc.cancel(id);
        }
    }

    /// Stops a server and starts it again (with the spec given, when it is the same server).
    pub fn restart(&self, key: &str, spec: Option<ServerSpec>) {
        let Some(entry) = existing(&self.shared, key) else {
            return;
        };
        let has_docs = {
            let mut core = lock(&entry.core);
            core.crashes.clear();
            if let Some(spec) = spec.filter(|spec| spec.id == key) {
                core.spec = spec;
            }
            !core.docs.is_empty()
        };
        teardown(
            &self.shared,
            &entry,
            ServerState::Stopped,
            "Restarting the language server.".to_string(),
        );
        if has_docs {
            start_in_background(&self.shared, &entry);
        }
    }

    /// Stops a server and forgets it.
    pub fn stop(&self, key: &str) {
        if let Some(entry) = existing(&self.shared, key) {
            teardown(
                &self.shared,
                &entry,
                ServerState::Stopped,
                "Stopped.".to_string(),
            );
            lock(&self.shared.entries).remove(key);
        }
    }

    /// The state of a server, or None when the host has never run it.
    pub fn state(&self, key: &str) -> Option<ServerState> {
        existing(&self.shared, key).map(|entry| lock(&entry.core).state)
    }

    /// Keys of the servers that are running now.
    pub fn live_servers(&self) -> Vec<String> {
        let entries: Vec<Arc<Entry>> = lock(&self.shared.entries).values().cloned().collect();
        let mut live: Vec<String> = entries
            .iter()
            .filter_map(|entry| {
                let core = lock(&entry.core);
                core.is_connected().then(|| core.spec.id.clone())
            })
            .collect();
        live.sort();
        live
    }

    /// Stops the servers that have not been used for the idle limit. The caller decides when to check.
    pub fn reap_idle(&self) {
        let entries: Vec<Arc<Entry>> = lock(&self.shared.entries).values().cloned().collect();
        let limit = self.shared.options.idle;
        for entry in entries {
            let stale = {
                let core = lock(&entry.core);
                core.is_connected() && core.last_used.elapsed() >= limit
            };
            if stale {
                let message = format!(
                    "Stopped after {} minutes without use.",
                    limit.as_secs() / 60
                );
                teardown(&self.shared, &entry, ServerState::Stopped, message);
            }
        }
    }

    /// Stops every server and forgets them all.
    pub fn shutdown(&self) {
        let entries: Vec<Arc<Entry>> = lock(&self.shared.entries)
            .drain()
            .map(|(_, entry)| entry)
            .collect();
        for entry in entries {
            teardown(
                &self.shared,
                &entry,
                ServerState::Stopped,
                "Stopped.".to_string(),
            );
        }
        lock(&self.shared.owners).clear();
    }
}

fn run(
    shared: &Arc<HostShared>,
    entry: &Arc<Entry>,
    token: u64,
    method: &str,
    params: Value,
    timeout: Option<Duration>,
    temp: Option<TempDoc>,
) -> Outcome {
    let temp_lock = temp.as_ref().map(|doc| {
        let mut core = lock(&entry.core);
        Arc::clone(
            core.temp_locks
                .entry(normalize_uri(&doc.uri))
                .or_insert_with(|| Arc::new(Mutex::new(()))),
        )
    });
    let _order = temp_lock.as_ref().map(|mutex| lock(&**mutex));
    let mut borrowed = false;
    if let Some(doc) = &temp {
        let (rpc, notices): (Option<Rpc>, Vec<_>) = {
            let mut core = lock(&entry.core);
            if core
                .docs
                .get(&normalize_uri(&doc.uri))
                .is_some_and(|existing| existing.open)
            {
                (None, Vec::new())
            } else {
                borrowed = true;
                let notices = core.open_doc(&doc.uri, &doc.language_id, 1, doc.text.clone(), false);
                (core.rpc.clone(), notices)
            }
        };
        send_all(rpc.as_ref(), notices);
    }
    let outcome = send_and_wait(shared, entry, token, method, params, timeout);
    drop(_order);
    if let (true, Some(doc)) = (borrowed, &temp) {
        release_borrow(shared, entry, &doc.uri);
    }
    outcome
}

fn send_and_wait(
    shared: &Arc<HostShared>,
    entry: &Arc<Entry>,
    token: u64,
    method: &str,
    params: Value,
    timeout: Option<Duration>,
) -> Outcome {
    start(shared, entry).map_err(|message| failure(&message))?;
    let rpc = lock(&entry.core).rpc.clone();
    let Some(rpc) = rpc else {
        return Err(failure("The language server is not running."));
    };
    let (id, receiver) = rpc
        .request(method, params)
        .map_err(|message| failure(&message))?;
    let early = {
        let mut core = lock(&entry.core);
        core.requests.insert(token, id);
        core.cancelled.remove(&token)
    };
    if early {
        rpc.cancel(id);
    }
    let reply = wait_for(&receiver, timeout.unwrap_or(shared.options.request));
    {
        let mut core = lock(&entry.core);
        core.requests.remove(&token);
        core.cancelled.remove(&token);
    }
    match reply {
        None => {
            rpc.cancel(id);
            Err(cancelled_failure())
        }
        Some(Ok(result)) => {
            let capped = cap_reply(method, result, MAX_MESSAGE_BYTES);
            Ok(Answer {
                result: capped.result,
                truncated: capped.truncated,
            })
        }
        Some(Err(error)) if error.is_cancelled() => Err(cancelled_failure()),
        Some(Err(error)) => Err(failure(&error.message)),
    }
}

/// Drops one borrowed use of a request document, and closes it when nothing else holds it open.
fn release_borrow(shared: &HostShared, entry: &Entry, uri: &str) {
    let (events, notices, rpc) = {
        let mut guard = lock(&entry.core);
        let core = &mut *guard;
        let Some(doc) = core.docs.get_mut(&normalize_uri(uri)) else {
            return;
        };
        doc.refs = doc.refs.saturating_sub(1);
        if doc.open || doc.refs > 0 {
            return;
        }
        let (events, notices) = core.close_doc(uri);
        (events, notices, core.rpc.clone())
    };
    emit_all(&shared.emit, events);
    send_all(rpc.as_ref(), notices);
}
