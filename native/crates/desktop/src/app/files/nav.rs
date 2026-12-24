//! The Files editor's language server labels and diagnostic conversion.

use crate::files_ui::{Diagnostic, DiagnosticSeverity};
use dawsha_lsp::host::HostOptions;
use dawsha_lsp::launch::{Launcher, ProcessLauncher};
use dawsha_lsp::nav_client::{LspNavClient, NavPosition, NavQuery};
use dawsha_lsp::nav_extras::{CallDirection, ServerCall, ServerHover, ServerLocation};
use dawsha_lsp::servers::{Bundled, DetectDeps, NodeCommand};
use dawsha_lsp::service::{DiagnosticsEvent, LspService, ServiceSink, StateEvent};
use dawsha_lsp::types::ContentChange;
use dawsha_lsp::types::ServerState;
use dawsha_lsp::workspace_typescript::WorkspaceTypescript;
use serde_json::{json, Value};
use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicU64, Ordering};
use std::sync::{Arc, Mutex, OnceLock};

static NEXT_NAVIGATION_REQUEST: AtomicU64 = AtomicU64::new(1);
static LATEST_WORKSPACE_CHOICE: AtomicU64 = AtomicU64::new(0);
static WORKSPACE_CHOICE_LOCK: Mutex<()> = Mutex::new(());

/// Allocates a request id for a cancellable navigation request.
pub fn next_request_id() -> Result<u64, String> {
    NEXT_NAVIGATION_REQUEST
        .try_update(Ordering::SeqCst, Ordering::SeqCst, |current| {
            current.checked_add(1)
        })
        .map_err(|_| "Code navigation has run out of request ids.".to_string())
}

/// Finds the identifier at a character offset and returns its one-based line and column.
pub fn identifier_at(text: &str, offset: usize) -> Option<(String, u64, u64)> {
    let chars: Vec<char> = text.chars().collect();
    if offset >= chars.len() {
        return None;
    }
    let is_start =
        |character: char| character == '_' || character == '$' || character.is_alphabetic();
    let is_continue = |character: char| is_start(character) || character.is_numeric();
    let mut start = offset;
    while start > 0 && is_continue(chars[start - 1]) {
        start -= 1;
    }
    if !is_start(chars.get(start).copied()?) {
        return None;
    }
    let mut end = start + 1;
    while end < chars.len() && is_continue(chars[end]) {
        end += 1;
    }
    let before = chars[..start].iter().collect::<String>();
    let line = before
        .chars()
        .filter(|character| *character == '\n')
        .count();
    let column = before.rsplit('\n').next()?.encode_utf16().count();
    Some((
        chars[start..end].iter().collect(),
        u64::try_from(line + 1).ok()?,
        u64::try_from(column + 1).ok()?,
    ))
}

/// Converts an absolute language-server path to a slash-separated project path.
pub fn project_relative(folder: &str, file: &str) -> Option<String> {
    let root = clean_path(folder)?;
    let full = clean_path(file)?;
    if full.len() <= root.len()
        || !root.iter().zip(&full).all(|(left, right)| {
            if cfg!(windows) {
                left.eq_ignore_ascii_case(right)
            } else {
                left == right
            }
        })
    {
        return None;
    }
    Some(full[root.len()..].join("/"))
}

/// Reads document symbols from the language service used by the active editor.
pub fn outline_symbols(
    folder: &str,
    path: &str,
) -> Result<Vec<crate::files_ui::OutlineSymbol>, String> {
    if dawsha_lsp::types::Language::for_path(path).is_none() {
        return Err("This file type has no language service for an outline.".to_string());
    }
    let answer = service(folder).ask(
        folder,
        path,
        "textDocument/documentSymbol",
        json!({}),
        None,
        None,
    );
    match answer {
        Ok(answer) => Ok(parse_outline_symbols(&answer.result)),
        Err(failure) => Err(failure.message),
    }
}

/// Converts hierarchical document symbols or flat symbol information into rows for the inspector.
pub fn parse_outline_symbols(raw: &Value) -> Vec<crate::files_ui::OutlineSymbol> {
    let mut symbols = Vec::new();
    let Some(items) = raw.as_array() else {
        return symbols;
    };
    for item in items {
        collect_outline_symbol(item, 0, &mut symbols);
    }
    symbols
}

fn collect_outline_symbol(
    raw: &Value,
    depth: usize,
    out: &mut Vec<crate::files_ui::OutlineSymbol>,
) {
    if out.len() >= 200 || depth >= 16 {
        return;
    }
    let name = raw.get("name").and_then(Value::as_str).unwrap_or_default();
    let kind = raw.get("kind").and_then(Value::as_u64).map(symbol_kind);
    let range = raw.get("range").or_else(|| {
        raw.get("location")
            .and_then(|location| location.get("range"))
    });
    let line = range
        .and_then(|range| range.get("start"))
        .and_then(|start| start.get("line"))
        .and_then(Value::as_u64)
        .and_then(|line| usize::try_from(line.saturating_add(1)).ok());
    if !name.trim().is_empty() {
        if let (Some(kind), Some(line)) = (kind, line) {
            out.push(crate::files_ui::OutlineSymbol {
                name: name.to_string(),
                kind: kind.to_string(),
                line,
                depth,
            });
        }
    }
    if let Some(children) = raw.get("children").and_then(Value::as_array) {
        for child in children {
            collect_outline_symbol(child, depth.saturating_add(1), out);
        }
    }
}

pub(super) fn symbol_kind(kind: u64) -> &'static str {
    match kind {
        1 => "file",
        2 => "module",
        3 => "namespace",
        4 => "package",
        5 => "class",
        6 => "method",
        7 => "property",
        8 => "field",
        9 => "constructor",
        10 => "enum",
        11 => "interface",
        12 => "function",
        13 => "variable",
        14 => "constant",
        15 => "string",
        16 => "number",
        17 => "boolean",
        18 => "array",
        19 => "object",
        20 => "key",
        21 => "null",
        22 => "enum member",
        23 => "struct",
        24 => "event",
        25 => "operator",
        26 => "type parameter",
        _ => "symbol",
    }
}

fn clean_path(path: &str) -> Option<Vec<String>> {
    let normalized = path.replace('\\', "/");
    let mut parts = Vec::new();
    for (index, part) in normalized.split('/').enumerate() {
        match part {
            "" | "." => {}
            ".." => {
                parts.pop()?;
            }
            value if index == 0 && value.ends_with(':') => parts.push(value.to_string()),
            value => parts.push(value.to_string()),
        }
    }
    if !normalized.starts_with('/')
        && !normalized
            .chars()
            .nth(1)
            .is_some_and(|character| character == ':')
    {
        return None;
    }
    if normalized.starts_with('/') {
        parts.insert(0, "/".to_string());
    }
    Some(parts)
}

/// The status-bar text Dawsha 1 shows for a language server state.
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
        ServerState::Missing => state
            .message
            .clone()
            .unwrap_or_else(|| status_label(Some(ServerState::Missing)).to_string()),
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
static SERVICES: OnceLock<Mutex<std::collections::HashMap<String, Arc<LspService>>>> =
    OnceLock::new();

fn event_queue() -> &'static Mutex<Vec<Event>> {
    EVENTS.get_or_init(|| Mutex::new(Vec::new()))
}

type RawDiagnostics = std::collections::HashMap<(String, String), Vec<Value>>;
static RAW: OnceLock<Mutex<RawDiagnostics>> = OnceLock::new();

fn raw_store() -> &'static Mutex<RawDiagnostics> {
    RAW.get_or_init(Default::default)
}

/// A document's problems as the server sent them, codes included, for asking it to fix one.
pub fn raw_diagnostics(folder: &str, path: &str) -> Vec<Value> {
    raw_store()
        .lock()
        .ok()
        .and_then(|held| held.get(&(folder.to_string(), path.to_string())).cloned())
        .unwrap_or_default()
}

struct FilesSink;

impl ServiceSink for FilesSink {
    fn diagnostics(&self, event: DiagnosticsEvent) {
        if let Ok(mut held) = raw_store().lock() {
            held.insert(
                (event.folder.clone(), event.path.replace('\\', "/")),
                event.diagnostics.clone(),
            );
        }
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

struct SystemDeps {
    folder: PathBuf,
}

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
        let project_bin = self
            .folder
            .join("node_modules")
            .join(".bin")
            .join("typescript-language-server");
        let executable = if project_bin.is_file() {
            project_bin
        } else {
            self.find_executable("typescript-language-server")?
        };
        let bin = executable.parent()?;
        let modules = bin.parent()?;
        let package = modules.join("typescript-language-server");
        let cli = package.join("lib").join("cli.mjs");
        let tsserver = modules.join("typescript").join("lib").join("tsserver.js");
        (cli.is_file() && tsserver.is_file()).then_some(Bundled { cli, tsserver })
    }

    fn exists(&self, path: &Path) -> bool {
        path.is_file()
    }

    fn workspace_typescript_approved(&self, folder: &Path, tsserver: &Path) -> bool {
        approvals().is_ok_and(|store| store.approved(folder, tsserver))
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

fn approvals() -> Result<WorkspaceTypescript, String> {
    let folder = crate::bridge::user_data_dir()
        .ok_or_else(|| "The Dawsha data folder is not available.".to_string())?;
    Ok(WorkspaceTypescript::new(
        folder.join("lsp-workspace-typescript.json"),
    ))
}

/// Reads the project-owned TypeScript server and its exact-version approval.
pub fn workspace_typescript_status(
    folder: &Path,
) -> Result<Option<crate::files_ui::WorkspaceTypescriptStatus>, String> {
    let store = approvals()?;
    workspace_typescript_status_with(folder, &store)
}

/// Reads project TypeScript status using an explicit approvals file, for isolated callers and tests.
pub fn workspace_typescript_status_with(
    folder: &Path,
    store: &WorkspaceTypescript,
) -> Result<Option<crate::files_ui::WorkspaceTypescriptStatus>, String> {
    let Some(path) = store.candidate(folder) else {
        return Ok(None);
    };
    Ok(Some(crate::files_ui::WorkspaceTypescriptStatus {
        approved: store.approved(folder, &path),
        path: path.to_string_lossy().into_owned(),
    }))
}

/// Approves or revokes the project's own TypeScript server.
pub fn choose_workspace_typescript(
    folder: &Path,
    approve: bool,
) -> Result<Option<crate::files_ui::WorkspaceTypescriptStatus>, String> {
    let store = approvals()?;
    choose_workspace_typescript_with(folder, approve, &store)
}

/// Marks a TypeScript choice as the latest request before its task starts.
pub fn mark_workspace_typescript_choice(id: u64) {
    LATEST_WORKSPACE_CHOICE.store(id, Ordering::SeqCst);
}

/// Applies the latest project TypeScript choice in a serialized store update.
pub fn choose_workspace_typescript_request(
    folder: &Path,
    approve: bool,
    id: u64,
) -> Result<Option<crate::files_ui::WorkspaceTypescriptStatus>, String> {
    let _guard = WORKSPACE_CHOICE_LOCK
        .lock()
        .map_err(|_| "The TypeScript approval store is unavailable.".to_string())?;
    if LATEST_WORKSPACE_CHOICE.load(Ordering::SeqCst) != id {
        return Err("The TypeScript choice was replaced by a newer request.".to_string());
    }
    choose_workspace_typescript(folder, approve)
}

/// Approves or revokes a project TypeScript server using an explicit approvals file.
pub fn choose_workspace_typescript_with(
    folder: &Path,
    approve: bool,
    store: &WorkspaceTypescript,
) -> Result<Option<crate::files_ui::WorkspaceTypescriptStatus>, String> {
    if approve {
        store
            .approve(folder)
            .map_err(|_| "Could not save the TypeScript approval.".to_string())?;
    } else {
        store
            .revoke(folder)
            .map_err(|_| "Could not remove the TypeScript approval.".to_string())?;
    }
    workspace_typescript_status_with(folder, store)
}

/// The desktop's shared language service. It starts servers only after a supported file is opened.
pub fn service(folder: &str) -> Arc<LspService> {
    let services = SERVICES.get_or_init(|| Mutex::new(std::collections::HashMap::new()));
    if let Ok(mut services) = services.lock() {
        return Arc::clone(services.entry(folder.to_string()).or_insert_with(|| {
            let launcher: Arc<dyn Launcher> = Arc::new(ProcessLauncher);
            let detect: Arc<dyn DetectDeps> = Arc::new(SystemDeps {
                folder: PathBuf::from(folder),
            });
            let sink: Arc<dyn ServiceSink> = Arc::new(FilesSink);
            Arc::new(LspService::new(
                HostOptions::default(),
                launcher,
                detect,
                sink,
            ))
        }));
    }
    let launcher: Arc<dyn Launcher> = Arc::new(ProcessLauncher);
    let detect: Arc<dyn DetectDeps> = Arc::new(SystemDeps {
        folder: PathBuf::from(folder),
    });
    let sink: Arc<dyn ServiceSink> = Arc::new(FilesSink);
    Arc::new(LspService::new(
        HostOptions::default(),
        launcher,
        detect,
        sink,
    ))
}

/// Starts or updates the server document from the active editor text.
pub fn open_or_change(
    folder: &str,
    path: &str,
    version: i64,
    text: &str,
    was_open: bool,
) -> Option<dawsha_lsp::service::LspState> {
    let lsp = service(folder);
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
    service(folder).close(folder, path);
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

/// A navigation result that can safely be opened in a Files tab.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Hit {
    /// Project-relative path.
    pub path: String,
    /// One-based line.
    pub line: usize,
    /// One-based column.
    pub column: usize,
}

/// A result row in the current navigation panel.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct NavRow {
    /// Destination in the project.
    pub hit: Hit,
    /// Row label.
    pub label: String,
    /// Optional source preview or additional detail.
    pub detail: String,
}

/// Navigation content shown above the editor.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct NavPanel {
    /// Panel heading.
    pub title: String,
    /// Clickable rows.
    pub rows: Vec<NavRow>,
    /// Explanatory or error text.
    pub note: String,
}

/// Makes a server location safe for opening and viewing in the project.
pub fn safe_hit(folder: &str, location: &ServerLocation) -> Option<Hit> {
    if location.outside || location.line == 0 || location.column == 0 {
        return None;
    }
    let path = project_relative(folder, &location.file)?;
    Some(Hit {
        path,
        line: usize::try_from(location.line).ok()?,
        column: usize::try_from(location.column).ok()?,
    })
}

/// Queries a definition, implementation, or reference at the given one-based position.
pub fn query(
    folder: &str,
    path: &str,
    text: &str,
    position: NavPosition,
    kind: NavQuery,
) -> Result<Vec<ServerLocation>, String> {
    let language = dawsha_lsp::types::Language::for_path(path)
        .ok_or_else(|| "This file type has no code navigation service.".to_string())?;
    let file = Path::new(folder).join(path);
    LspNavClient::new(service(folder), folder, language).query(&file, text, position, kind)
}

/// Queries code navigation with a request id the Files window can cancel.
pub fn query_cancellable(
    folder: &str,
    path: &str,
    text: &str,
    position: NavPosition,
    kind: NavQuery,
    request_id: u64,
) -> Result<Vec<ServerLocation>, String> {
    let language = dawsha_lsp::types::Language::for_path(path)
        .ok_or_else(|| "This file type has no code navigation service.".to_string())?;
    let file = Path::new(folder).join(path);
    LspNavClient::new(service(folder), folder, language)
        .query_cancellable(&file, text, position, kind, request_id)
}

/// Gets hover text at the given one-based position.
pub fn hover(
    folder: &str,
    path: &str,
    text: &str,
    position: NavPosition,
) -> Result<ServerHover, String> {
    let language = dawsha_lsp::types::Language::for_path(path)
        .ok_or_else(|| "This file type has no code navigation service.".to_string())?;
    let file = Path::new(folder).join(path);
    LspNavClient::new(service(folder), folder, language).hover(&file, text, position)
}

/// Gets incoming callers or outgoing calls at the given one-based position.
pub fn calls(
    folder: &str,
    path: &str,
    text: &str,
    position: NavPosition,
    direction: CallDirection,
) -> Result<Vec<ServerCall>, String> {
    let language = dawsha_lsp::types::Language::for_path(path)
        .ok_or_else(|| "This file type has no code navigation service.".to_string())?;
    let file = Path::new(folder).join(path);
    LspNavClient::new(service(folder), folder, language).calls(&file, text, position, direction)
}

/// Gets the text edits for renaming the symbol at the given one-based position.
pub fn rename(
    folder: &str,
    path: &str,
    text: &str,
    position: NavPosition,
    new_name: &str,
) -> Result<Vec<dawsha_lsp::nav_extras::ServerFileEdits>, String> {
    let language = dawsha_lsp::types::Language::for_path(path)
        .ok_or_else(|| "This file type has no code navigation service.".to_string())?;
    let file = Path::new(folder).join(path);
    LspNavClient::new(service(folder), folder, language).rename(&file, text, position, new_name)
}
