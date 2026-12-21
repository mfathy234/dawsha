//! The Files editor's language server labels and diagnostic conversion.

use crate::files_ui::{Diagnostic, DiagnosticSeverity};
use dawsha_lsp::host::HostOptions;
use dawsha_lsp::launch::{Launcher, ProcessLauncher};
use dawsha_lsp::servers::{Bundled, DetectDeps, NodeCommand};
use dawsha_lsp::service::{DiagnosticsEvent, LspService, ServiceSink, StateEvent};
use dawsha_lsp::types::ContentChange;
use dawsha_lsp::types::ServerState;
use serde_json::Value;
use std::path::{Path, PathBuf};
use std::sync::{Arc, Mutex, OnceLock};

/// The status-bar text Electron shows for a language server state.
pub fn status_label(state: Option<ServerState>) -> &'static str {
    match state {
        None | Some(ServerState::Idle) => "",
        Some(ServerState::Starting | ServerState::Loading) => "Loading",
        Some(ServerState::Ready) => "Ready",
        Some(ServerState::Missing) => "No language server",
        Some(ServerState::Stopped | ServerState::Error) => "Stopped",
    }
}

/// The status-bar text, including the server's loading detail when it has one.
pub fn status_text(state: &dawsha_lsp::service::LspState) -> String {
    match state.state {
        ServerState::Loading | ServerState::Starting => state
            .message
            .clone()
            .unwrap_or_else(|| status_label(Some(state.state)).to_string()),
        other => status_label(Some(other)).to_string(),
    }
}

/// Converts LSP diagnostics into the Files Problems model, ignoring malformed entries.
pub fn diagnostics_from_values(path: &str, values: &[Value]) -> Vec<Diagnostic> {
    values
        .iter()
        .filter_map(|value| diagnostic_from_value(path, value))
        .collect()
}

/// A server event received outside the window thread.
#[derive(Debug)]
pub enum Event {
    /// Diagnostics for one open document.
    Diagnostics(DiagnosticsEvent),
    /// A language server changed state.
    State(StateEvent),
}

static EVENTS: OnceLock<Mutex<Vec<Event>>> = OnceLock::new();
static SERVICE: OnceLock<Arc<LspService>> = OnceLock::new();

fn event_queue() -> &'static Mutex<Vec<Event>> {
    EVENTS.get_or_init(|| Mutex::new(Vec::new()))
}

struct FilesSink;

impl ServiceSink for FilesSink {
    fn diagnostics(&self, event: DiagnosticsEvent) {
        if let Ok(mut events) = event_queue().lock() {
            events.push(Event::Diagnostics(event));
        }
    }

    fn state(&self, event: StateEvent) {
        if let Ok(mut events) = event_queue().lock() {
            events.push(Event::State(event));
        }
    }
}

struct SystemDeps;

impl DetectDeps for SystemDeps {
    fn find_executable(&self, name: &str) -> Option<PathBuf> {
        let path = std::env::var_os("PATH")?;
        let suffixes = if cfg!(windows) {
            vec![".exe", ".cmd", ".bat", ""]
        } else {
            vec![""]
        };
        std::env::split_paths(&path).find_map(|directory| {
            suffixes.iter().find_map(|suffix| {
                let candidate = directory.join(format!("{name}{suffix}"));
                candidate.is_file().then_some(candidate)
            })
        })
    }

    fn can_install_csharp(&self) -> bool {
        self.find_executable("dotnet").is_some()
    }

    fn bundled_typescript(&self) -> Option<Bundled> {
        None
    }

    fn exists(&self, path: &Path) -> bool {
        path.is_file()
    }

    fn workspace_typescript_approved(&self, _folder: &Path, _tsserver: &Path) -> bool {
        false
    }

    fn solution_for(&self, folder: &Path, _file: &Path) -> Option<PathBuf> {
        std::fs::read_dir(folder)
            .ok()?
            .filter_map(Result::ok)
            .map(|entry| entry.path())
            .find(|path| {
                path.extension()
                    .and_then(|extension| extension.to_str())
                    .is_some_and(|extension| {
                        extension.eq_ignore_ascii_case("sln")
                            || extension.eq_ignore_ascii_case("slnx")
                    })
            })
    }

    fn node(&self) -> Option<NodeCommand> {
        self.find_executable("node").map(|path| NodeCommand {
            command: path.to_string_lossy().into_owned(),
            env: Vec::new(),
        })
    }

    fn log_directory(&self, root: &Path) -> PathBuf {
        let base = crate::bridge::user_data_dir().unwrap_or_else(std::env::temp_dir);
        let folder = root
            .file_name()
            .map(|name| name.to_string_lossy().into_owned())
            .unwrap_or_else(|| "project".to_string());
        base.join("logs").join("lsp").join(folder)
    }
}

/// The desktop's shared language service. It starts servers only after a supported file is opened.
pub fn service() -> Arc<LspService> {
    Arc::clone(SERVICE.get_or_init(|| {
        let launcher: Arc<dyn Launcher> = Arc::new(ProcessLauncher);
        let detect: Arc<dyn DetectDeps> = Arc::new(SystemDeps);
        let sink: Arc<dyn ServiceSink> = Arc::new(FilesSink);
        Arc::new(LspService::new(
            HostOptions::default(),
            launcher,
            detect,
            sink,
        ))
    }))
}

/// Starts or updates the server document from the active editor text.
pub fn open_or_change(
    folder: &str,
    path: &str,
    version: i64,
    text: &str,
    was_open: bool,
) -> Option<dawsha_lsp::service::LspState> {
    let lsp = service();
    if was_open {
        lsp.change(
            folder,
            path,
            version,
            &[ContentChange {
                range: None,
                text: text.to_string(),
            }],
        );
        lsp.state(folder, path)
    } else {
        lsp.open(folder, path, version, text.to_string())
    }
}

/// Closes a server document after the editor tab is really closed.
pub fn close(folder: &str, path: &str) {
    service().close(folder, path);
}

/// Removes queued server notifications for the window thread.
pub fn take_events() -> Vec<Event> {
    match event_queue().lock() {
        Ok(mut events) => std::mem::take(&mut *events),
        Err(_) => Vec::new(),
    }
}

fn diagnostic_from_value(path: &str, value: &Value) -> Option<Diagnostic> {
    let line = value
        .get("range")?
        .get("start")?
        .get("line")?
        .as_u64()?
        .saturating_add(1);
    let line = usize::try_from(line).ok()?;
    let message = value.get("message")?.as_str()?.trim();
    if message.is_empty() {
        return None;
    }
    let severity = match value.get("severity").and_then(Value::as_u64) {
        Some(1) => DiagnosticSeverity::Error,
        Some(2) => DiagnosticSeverity::Warning,
        Some(3) => DiagnosticSeverity::Information,
        Some(4) => DiagnosticSeverity::Hint,
        _ => DiagnosticSeverity::Error,
    };
    Some(Diagnostic {
        path: path.replace('\\', "/"),
        line,
        severity,
        message: message.to_string(),
    })
}
