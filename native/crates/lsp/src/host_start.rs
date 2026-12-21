//! Starts a language server (launch, handshake, documents), ends it (teardown, crashes) and keeps the start-up rules.

use crate::capabilities::client_capabilities;
use crate::host_incoming::on_incoming;
use crate::host_state::{
    did_open, emit_all, lock, root_name, send_all, Entry, HostShared, Notice, CRASH_WINDOW,
    LOAD_GRACE, MAX_CRASHES,
};
use crate::launch::Transport;
use crate::rpc::{wait_for, Handler, OnClose, Rpc};
use crate::spec::ServerSpec;
use crate::text::root_uri;
use crate::types::ServerState;
use serde_json::{json, Value};
use std::sync::{Arc, Weak};
use std::thread;
use std::time::Instant;

fn sync_kind(result: &Value) -> u8 {
    let sync = result.pointer("/capabilities/textDocumentSync");
    let raw = match sync {
        Some(Value::Number(number)) => number.as_u64(),
        Some(Value::Object(object)) => object.get("change").and_then(Value::as_u64),
        _ => None,
    };
    raw.and_then(|value| u8::try_from(value).ok())
        .filter(|value| *value <= 2)
        .unwrap_or(2)
}

/// Stops the server, emits its new state, cancels what is waiting on it, and ends its process.
pub fn teardown(shared: &HostShared, entry: &Entry, state: ServerState, message: String) {
    let (rpc, kill, pending, event) = {
        let mut core = lock(&entry.core);
        core.generation += 1;
        let rpc = core.rpc.take();
        let kill = core.kill.take();
        let pending: Vec<i64> = core.requests.values().copied().collect();
        let event = core.set_state(state, Some(message));
        (rpc, kill, pending, event)
    };
    emit_all(&shared.emit, event.into_iter().collect());
    if let Some(rpc) = &rpc {
        for id in pending {
            rpc.cancel(id);
        }
        if let Ok((_, receiver)) = rpc.request("shutdown", Value::Null) {
            let _ = wait_for(&receiver, shared.options.stop);
        }
        let _ = rpc.notify("exit", Value::Null);
    }
    if let Some(kill) = kill {
        kill();
    }
}

fn fail_start(shared: &HostShared, entry: &Entry, generation: u64, message: String) -> String {
    let current = lock(&entry.core).generation == generation;
    if current {
        teardown(shared, entry, ServerState::Error, message.clone());
    }
    message
}

/// Starts the server if it is not running: launches it, runs the handshake, and opens the documents it already has.
/// Concurrent callers wait for the one start in progress.
pub fn start(shared: &Arc<HostShared>, entry: &Arc<Entry>) -> Result<(), String> {
    let _start = lock(&entry.start_lock);
    let (spec, generation) = {
        let mut core = lock(&entry.core);
        if core.is_connected() {
            return Ok(());
        }
        core.generation += 1;
        core.warmed = false;
        core.saw_progress = false;
        core.progress.clear();
        (core.spec.clone(), core.generation)
    };
    evict_for(shared, entry, &spec);
    let starting = lock(&entry.core).set_state(ServerState::Starting, None);
    emit_all(&shared.emit, starting.into_iter().collect());
    let transport = shared
        .launcher
        .launch(&spec)
        .map_err(|message| fail_start(shared, entry, generation, message))?;
    let Transport {
        input,
        output,
        kill,
        stderr,
        ..
    } = transport;
    let rpc = connect(shared, entry, &spec, generation, input, output);
    {
        let mut core = lock(&entry.core);
        if core.generation != generation {
            drop(core);
            kill();
            return Err("The language server was stopped.".to_string());
        }
        core.kill = Some(kill);
        core.stderr = Some(stderr);
        core.rpc = Some(rpc.clone());
    }
    handshake(shared, entry, &spec, generation, &rpc)
}

fn connect(
    shared: &Arc<HostShared>,
    entry: &Arc<Entry>,
    spec: &ServerSpec,
    generation: u64,
    input: Box<dyn std::io::Read + Send>,
    output: Box<dyn std::io::Write + Send>,
) -> Rpc {
    let weak: Weak<Entry> = Arc::downgrade(entry);
    let emit = Arc::clone(&shared.emit);
    let root = spec.root_path.clone();
    let handler: Handler = Arc::new(move |incoming| match weak.upgrade() {
        Some(entry) => on_incoming(&emit, &entry, &root, incoming),
        None => Value::Null,
    });
    let closing_weak = Arc::downgrade(entry);
    let closing_shared = Arc::clone(shared);
    let on_close: OnClose = Box::new(move || {
        if let Some(entry) = closing_weak.upgrade() {
            handle_exit(&closing_shared, &entry, generation);
        }
    });
    Rpc::connect(input, output, handler, on_close)
}

fn handshake(
    shared: &Arc<HostShared>,
    entry: &Arc<Entry>,
    spec: &ServerSpec,
    generation: u64,
    rpc: &Rpc,
) -> Result<(), String> {
    let root = &spec.root_path;
    let mut params = json!({
        "processId": std::process::id(),
        "clientInfo": { "name": "Dawsha" },
        "rootUri": root_uri(root),
        "rootPath": root.to_string_lossy(),
        "workspaceFolders": [{ "uri": root_uri(root), "name": root_name(root) }],
        "capabilities": client_capabilities()
    });
    if let Some(options) = &spec.initialization_options {
        params["initializationOptions"] = options.clone();
    }
    let (id, receiver) = rpc
        .request("initialize", params)
        .map_err(|message| fail_start(shared, entry, generation, message))?;
    let reply = match wait_for(&receiver, shared.options.start) {
        Some(reply) => reply,
        None => {
            rpc.cancel(id);
            return Err(fail_start(
                shared,
                entry,
                generation,
                "The language server did not start in time.".to_string(),
            ));
        }
    };
    let result = reply.map_err(|error| fail_start(shared, entry, generation, error.message))?;
    let (events, notices, grace) = {
        let mut core = lock(&entry.core);
        if core.generation != generation {
            return Err("The language server was stopped.".to_string());
        }
        core.sync = sync_kind(&result);
        let mut notices: Vec<Notice> = vec![("initialized".to_string(), json!({}))];
        notices.extend(
            spec.after_initialize
                .iter()
                .map(|(method, params)| (method.clone(), params.clone())),
        );
        notices.extend(core.docs.values().map(did_open));
        let ((mut events, load_notices), grace) = if spec.reports_load {
            core.await_load()
        } else {
            (
                (
                    core.set_state(ServerState::Ready, None)
                        .into_iter()
                        .collect(),
                    Vec::new(),
                ),
                false,
            )
        };
        notices.extend(load_notices);
        let (loading_events, loading_notices) = core.update_loading();
        events.extend(loading_events);
        notices.extend(loading_notices);
        core.last_used = Instant::now();
        (events, notices, grace)
    };
    emit_all(&shared.emit, events);
    send_all(Some(rpc), notices);
    if grace {
        schedule_grace(shared, entry, generation);
    }
    Ok(())
}

/// Ends a load that never reports progress: after the grace period the server counts as ready.
fn schedule_grace(shared: &Arc<HostShared>, entry: &Arc<Entry>, generation: u64) {
    let weak = Arc::downgrade(entry);
    let emit = Arc::clone(&shared.emit);
    thread::spawn(move || {
        thread::sleep(LOAD_GRACE);
        let Some(entry) = weak.upgrade() else {
            return;
        };
        let event = {
            let mut core = lock(&entry.core);
            if core.generation == generation
                && !core.saw_progress
                && core.state == ServerState::Loading
            {
                core.warmed = true;
                core.set_state(ServerState::Ready, None)
            } else {
                None
            }
        };
        emit_all(&emit, event.into_iter().collect());
    });
}

/// Records a crash. A server that crashed too often stays in Error until it is restarted; otherwise it is Stopped and can start again.
pub fn handle_exit(shared: &HostShared, entry: &Entry, generation: u64) {
    let (looping, detail) = {
        let mut core = lock(&entry.core);
        if core.generation != generation {
            return;
        }
        let now = Instant::now();
        core.crashes
            .retain(|at| now.duration_since(*at) < CRASH_WINDOW);
        core.crashes.push(now);
        let looping = core.crashes.len() >= MAX_CRASHES;
        let tail = core
            .stderr
            .as_ref()
            .map(|stderr| lock(stderr).clone())
            .unwrap_or_default();
        (
            looping,
            tail.trim()
                .lines()
                .rev()
                .find(|line| !line.is_empty())
                .unwrap_or_default()
                .to_string(),
        )
    };
    let message = if looping {
        "The language server keeps stopping. Restart it from the status bar.".to_string()
    } else if detail.is_empty() {
        "The language server stopped.".to_string()
    } else {
        format!(
            "The language server stopped. {}",
            detail.chars().take(160).collect::<String>()
        )
    };
    teardown(
        shared,
        entry,
        if looping {
            ServerState::Error
        } else {
            ServerState::Stopped
        },
        message,
    );
}

/// Stops the least recently used servers of the same language until one more may start.
fn evict_for(shared: &HostShared, entry: &Arc<Entry>, spec: &ServerSpec) {
    let others: Vec<Arc<Entry>> = lock(&shared.entries)
        .values()
        .filter(|other| !Arc::ptr_eq(other, entry))
        .cloned()
        .collect();
    let mut live: Vec<(Instant, Arc<Entry>)> = others
        .into_iter()
        .filter_map(|other| {
            let core = lock(&other.core);
            (core.is_connected() && core.spec.language == spec.language)
                .then_some((core.last_used, Arc::clone(&other)))
        })
        .collect();
    live.sort_by_key(|(used, _)| *used);
    while live.len() >= shared.options.max_per_language && !live.is_empty() {
        let (_, victim) = live.remove(0);
        teardown(
            shared,
            &victim,
            ServerState::Stopped,
            "Stopped to free memory for another project.".to_string(),
        );
    }
}

/// Starts a server on its own thread, for callers that do not wait for it.
pub fn start_in_background(shared: &Arc<HostShared>, entry: &Arc<Entry>) {
    let shared = Arc::clone(shared);
    let entry = Arc::clone(entry);
    thread::spawn(move || {
        let _ = start(&shared, &entry);
    });
}
