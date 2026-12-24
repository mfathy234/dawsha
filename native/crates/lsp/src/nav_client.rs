//! The code navigation engine for one project folder and language. It asks the language service and answers in the terms code navigation uses.

use crate::nav_extras::{
    calls, hover, locations, rename, CallDirection, ServerCall, ServerFileEdits, ServerHover,
    ServerLocation,
};
use crate::service::LspService;
use crate::service_routes::relative_to_project;
use crate::types::{Language, ServerState};
use serde_json::{json, Value};
use std::path::Path;
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::Arc;
use std::time::{Duration, Instant};

const WARM_LIMIT: Duration = Duration::from_secs(90);

/// The state of a navigation engine as the editor shows it.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum NavState {
    Starting,
    Ready,
    Missing,
    Stopped,
}

/// A one-based cursor position, as code navigation sends it.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct NavPosition {
    pub line: u64,
    pub column: u64,
}

/// Which lookup a query asks for.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum NavQuery {
    Definition,
    Implementation,
    References,
}

impl NavQuery {
    fn method(self) -> &'static str {
        match self {
            NavQuery::Definition => "textDocument/definition",
            NavQuery::Implementation => "textDocument/implementation",
            NavQuery::References => "textDocument/references",
        }
    }
}

fn nav_state(state: Option<ServerState>) -> NavState {
    match state {
        Some(ServerState::Starting) => NavState::Starting,
        None | Some(ServerState::Ready | ServerState::Loading | ServerState::Idle) => {
            NavState::Ready
        }
        Some(ServerState::Missing) => NavState::Missing,
        Some(_) => NavState::Stopped,
    }
}

fn zero_based(position: NavPosition) -> Value {
    json!({ "line": position.line.saturating_sub(1), "character": position.column.saturating_sub(1) })
}

/// Code navigation's engine for one folder and language, answering through the service that also serves the editor.
pub struct LspNavClient {
    service: Arc<LspService>,
    folder: String,
    language: Language,
    detached: AtomicBool,
}

impl LspNavClient {
    /// An engine for a folder's servers of one language.
    pub fn new(
        service: Arc<LspService>,
        folder: impl Into<String>,
        language: Language,
    ) -> LspNavClient {
        LspNavClient {
            service,
            folder: folder.into(),
            language,
            detached: AtomicBool::new(false),
        }
    }

    /// Ready, Starting, Missing or Stopped, from the service's state for this folder and language.
    pub fn state(&self) -> NavState {
        if self.detached.load(Ordering::SeqCst) {
            return NavState::Stopped;
        }
        nav_state(
            self.service
                .state_of(&self.folder, self.language)
                .map(|state| state.state),
        )
    }

    /// False while the server still loads its project.
    pub fn warmed(&self) -> bool {
        if self.detached.load(Ordering::SeqCst) {
            return true;
        }
        self.service
            .state_of(&self.folder, self.language)
            .is_some_and(|state| {
                !matches!(state.state, ServerState::Loading | ServerState::Starting)
            })
    }

    /// Waits up to 90 seconds for the project to load. A file (with its text) is opened for the server first, so it starts on it.
    pub fn warm_up(&self, file: Option<&Path>, text: Option<&str>) {
        if self.warmed() {
            return;
        }
        let rel = file.and_then(|path| relative_to_project(&self.folder, path));
        match (&rel, text) {
            (Some(rel), Some(text)) => {
                let _ = self.service.ask(
                    &self.folder,
                    rel,
                    "textDocument/documentSymbol",
                    json!({}),
                    Some(text.to_string()),
                    None,
                );
            }
            (Some(rel), None) if self.service.state_of(&self.folder, self.language).is_none() => {
                self.service.ensure(&self.folder, rel);
            }
            _ => {}
        }
        if self.warmed() {
            return;
        }
        let receiver = self.service.subscribe();
        if self.warmed() {
            return;
        }
        let deadline = Instant::now() + WARM_LIMIT;
        loop {
            let remaining = deadline.saturating_duration_since(Instant::now());
            if remaining.is_zero() {
                return;
            }
            match receiver.recv_timeout(remaining) {
                Ok(event)
                    if event.folder == self.folder
                        && event.state.language == self.language
                        && event.state.state != ServerState::Loading =>
                {
                    return
                }
                Ok(_) => {}
                Err(_) => return,
            }
        }
    }

    fn ask(&self, file: &Path, text: &str, method: &str, params: Value) -> Result<Value, String> {
        self.ask_with_id(file, text, method, params, None)
    }

    fn ask_with_id(
        &self,
        file: &Path,
        text: &str,
        method: &str,
        params: Value,
        request_id: Option<u64>,
    ) -> Result<Value, String> {
        let rel = relative_to_project(&self.folder, file)
            .filter(|rel| Language::for_path(rel) == Some(self.language))
            .ok_or_else(|| "This file is outside the project.".to_string())?;
        let text = Some(text.to_string());
        let answer = match request_id {
            Some(request_id) => {
                self.service
                    .ask_cancellable(&self.folder, &rel, method, params, text, request_id)
            }
            None => self
                .service
                .ask(&self.folder, &rel, method, params, text, None),
        };
        match answer {
            Ok(answer) => Ok(answer.result),
            Err(failure) => Err(failure.message),
        }
    }

    /// The places a definition, implementation or reference lookup names.
    pub fn query(
        &self,
        file: &Path,
        text: &str,
        position: NavPosition,
        kind: NavQuery,
    ) -> Result<Vec<ServerLocation>, String> {
        let mut params = json!({ "position": zero_based(position) });
        if kind == NavQuery::References {
            params["context"] = json!({ "includeDeclaration": true });
        }
        Ok(locations(&self.ask(file, text, kind.method(), params)?))
    }

    /// Queries a definition, implementation or reference that can be cancelled by `request_id`.
    pub fn query_cancellable(
        &self,
        file: &Path,
        text: &str,
        position: NavPosition,
        kind: NavQuery,
        request_id: u64,
    ) -> Result<Vec<ServerLocation>, String> {
        let mut params = json!({ "position": zero_based(position) });
        if kind == NavQuery::References {
            params["context"] = json!({ "includeDeclaration": true });
        }
        let answer = self.ask_with_id(file, text, kind.method(), params, Some(request_id))?;
        Ok(locations(&answer))
    }

    /// The hover text at a position.
    pub fn hover(
        &self,
        file: &Path,
        text: &str,
        position: NavPosition,
    ) -> Result<ServerHover, String> {
        Ok(hover(&self.ask(
            file,
            text,
            "textDocument/hover",
            json!({ "position": zero_based(position) }),
        )?))
    }

    /// The edits a rename to `new_name` would make, by file.
    pub fn rename(
        &self,
        file: &Path,
        text: &str,
        position: NavPosition,
        new_name: &str,
    ) -> Result<Vec<ServerFileEdits>, String> {
        rename(&self.ask(
            file,
            text,
            "textDocument/rename",
            json!({ "position": zero_based(position), "newName": new_name }),
        )?)
    }

    /// The callers (incoming) or callees (outgoing) of the symbol at a position.
    pub fn calls(
        &self,
        file: &Path,
        text: &str,
        position: NavPosition,
        direction: CallDirection,
    ) -> Result<Vec<ServerCall>, String> {
        calls(
            |method, params| self.ask(file, text, method, params),
            json!({ "position": zero_based(position) }),
            direction,
        )
    }

    /// Restarts the server for a file.
    pub fn restart(&self, path: &str) {
        self.service.restart(&self.folder, path);
    }

    /// Stops answering: the engine reports Stopped from now on.
    pub fn stop(&self) {
        self.detached.store(true, Ordering::SeqCst);
    }
}
