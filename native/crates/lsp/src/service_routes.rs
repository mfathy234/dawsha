//! The language service's routing: which open document belongs to which server, the last state of each server, and the events that come back from the host.

use crate::host::Failure;
use crate::host::HostEvent;
use crate::servers::DetectDeps;
use crate::servers::Detection;
use crate::service::ServiceSink;
use crate::service::{DiagnosticsEvent, LspState, StateEvent};
use crate::spec::ServerSpec;
use crate::types::Language;
use dawsha_git::{fold_case, real_path, repo_root};
use std::collections::HashMap;
use std::path::{Path, PathBuf};
use std::sync::mpsc::Sender;
use std::sync::Arc;
use std::sync::{Mutex, MutexGuard};
use std::time::Instant;

#[derive(Clone)]
pub(crate) struct Doc {
    pub(crate) folder: String,
    pub(crate) rel: String,
    pub(crate) full: PathBuf,
    pub(crate) uri: String,
    pub(crate) language: Language,
    pub(crate) version: i64,
    pub(crate) spec: Option<ServerSpec>,
    pub(crate) text: Option<String>,
}

#[derive(Clone)]
pub(crate) struct KeyInfo {
    pub(crate) folder: String,
    pub(crate) language: Language,
    pub(crate) label: String,
}

#[derive(Default)]
pub(crate) struct Routes {
    pub(crate) docs: HashMap<String, Doc>,
    pub(crate) by_uri: HashMap<String, String>,
    pub(crate) keys: HashMap<String, KeyInfo>,
    pub(crate) states: HashMap<String, LspState>,
    pub(crate) detections: HashMap<String, Detection>,
    pub(crate) inflight: HashMap<u64, u64>,
    pub(crate) cancelled: HashMap<u64, Instant>,
    pub(crate) next_token: u64,
}

pub(crate) struct Shared {
    pub(crate) routes: Mutex<Routes>,
    pub(crate) detect: Arc<dyn DetectDeps>,
    pub(crate) sink: Arc<dyn ServiceSink>,
    pub(crate) subscribers: Mutex<Vec<Sender<StateEvent>>>,
}

pub(crate) fn lock<T>(mutex: &Mutex<T>) -> MutexGuard<'_, T> {
    mutex
        .lock()
        .unwrap_or_else(|poisoned| poisoned.into_inner())
}

pub(crate) fn doc_key(folder: &str, rel: &str) -> String {
    format!("{folder}\0{rel}")
}

pub(crate) fn state_key(folder: &str, language: Language) -> String {
    format!("{folder}\0{}", language.as_str())
}

pub(crate) fn uri_key(key: &str, uri: &str) -> String {
    format!("{key}\0{uri}")
}

pub(crate) fn failure(message: &str) -> Failure {
    Failure {
        message: message.to_string(),
        cancelled: false,
    }
}

pub(crate) fn remember(
    shared: &Shared,
    folder: &str,
    language: Language,
    state: LspState,
) -> LspState {
    lock(&shared.routes)
        .states
        .insert(state_key(folder, language), state.clone());
    shared.sink.state(StateEvent {
        folder: folder.to_string(),
        state: state.clone(),
    });
    lock(&shared.subscribers).retain(|subscriber| {
        subscriber
            .send(StateEvent {
                folder: folder.to_string(),
                state: state.clone(),
            })
            .is_ok()
    });
    state
}

pub(crate) fn on_host_event(shared: &Shared, event: HostEvent) {
    match event {
        HostEvent::Diagnostics {
            key,
            uri,
            diagnostics,
        } => {
            let target = {
                let routes = lock(&shared.routes);
                routes
                    .by_uri
                    .get(&uri_key(&key, &uri))
                    .and_then(|doc_key| routes.docs.get(doc_key))
                    .map(|doc| (doc.folder.clone(), doc.rel.clone()))
            };
            if let Some((folder, path)) = target {
                shared.sink.diagnostics(DiagnosticsEvent {
                    folder,
                    path,
                    diagnostics,
                });
            }
        }
        HostEvent::State {
            key,
            state,
            message,
        } => {
            let info = lock(&shared.routes).keys.get(&key).cloned();
            if let Some(info) = info {
                let next = LspState {
                    language: info.language,
                    state,
                    server: Some(info.label),
                    message,
                    can_install: None,
                };
                remember(shared, &info.folder, info.language, next);
            }
        }
    }
}

/// The path of a file relative to its project's repository root, or None when it is outside.
pub fn relative_to_project(folder: &str, full: &Path) -> Option<String> {
    let root = real_path(Path::new(
        &repo_root(folder).unwrap_or_else(|| folder.to_string()),
    ))?;
    let file = real_path(full)?;
    let rest = file
        .strip_prefix(&root)
        .map(Path::to_path_buf)
        .ok()
        .or_else(|| {
            if cfg!(windows) {
                fold_case(&file)
                    .strip_prefix(fold_case(&root))
                    .ok()
                    .map(Path::to_path_buf)
            } else {
                None
            }
        })?;
    let text = rest.to_string_lossy().replace('\\', "/");
    let bytes = text.as_bytes();
    let drive = bytes.len() >= 2 && bytes[0].is_ascii_alphabetic() && bytes[1] == b':';
    (!text.is_empty() && !text.starts_with("..") && !drive).then_some(text)
}
