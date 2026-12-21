//! The Files view's state: the project it shows, the explorer's folders and selection, the open tabs, the search form and
//! its results, and the explorer dialogs. Pure, so the changes are tested without a window; the reads and writes that
//! feed them are in `app::files`.

use crate::files_load::ViewFile;
use crate::files_tree::{tree_rows, TreeRow};
use dawsha_files::{EntryKind, ExplorerListing, ProjectWatch, SearchRequest, SearchResult};
use std::collections::HashSet;
use std::sync::atomic::AtomicBool;
use std::sync::{Arc, Mutex};

/// The height of one line of the viewer, in pixels; a search hit scrolls by it.
pub const LINE_HEIGHT: f32 = 18.0;

/// The id of the viewer's scrollable, so a search hit can scroll it to its line.
pub fn viewer_id() -> iced::widget::Id {
    iced::widget::Id::new("files-viewer")
}

/// Which panel the left column shows.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub enum FilesMode {
    /// The project's tree.
    #[default]
    Explorer,
    /// Find in files.
    Search,
    /// Run and Debug for the current project.
    Debug,
}

/// What an open tab shows: the file while it loads, the file, or the reason it cannot be shown.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum TabBody {
    Loading,
    Ready(ViewFile),
    Failed(String),
}

/// One open file: its project-relative path, what it shows, and the line a search opened it at.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct OpenTab {
    pub path: String,
    pub body: TabBody,
    pub line: Option<usize>,
}

/// An explorer dialog: a new file or folder, a rename, a move, or a delete. Each names what it acts on.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Dialog {
    New {
        kind: EntryKind,
        parent: String,
        name: String,
        error: Option<String>,
    },
    Rename {
        path: String,
        name: String,
        error: Option<String>,
    },
    Move {
        path: String,
        destination: String,
        error: Option<String>,
    },
    Delete {
        path: String,
        kind: EntryKind,
    },
}

/// The find-in-files form: the query, its three switches and the file filter.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct SearchForm {
    pub query: String,
    pub match_case: bool,
    pub whole_word: bool,
    pub regex: bool,
    pub include: String,
}

impl SearchForm {
    /// The request the search runs with.
    pub fn request(&self) -> SearchRequest {
        SearchRequest {
            query: self.query.clone(),
            match_case: self.match_case,
            whole_word: self.whole_word,
            regex: self.regex,
            include: self.include.trim().to_string(),
        }
    }
}

/// Everything the Files view shows and remembers while it is open.
#[derive(Default)]
pub struct FilesState {
    /// The project folder the view shows.
    pub folder: Option<String>,
    /// The project's files, once listed.
    pub listing: Option<ExplorerListing>,
    pub loading: bool,
    /// Why the listing could not be read.
    pub error: Option<String>,
    /// The folders the user expanded.
    pub open_folders: HashSet<String>,
    /// The row the user last clicked.
    pub selected: Option<String>,
    /// Whether git-ignored files are shown in the tree.
    pub show_ignored: bool,
    pub mode: FilesMode,
    pub tabs: Vec<OpenTab>,
    /// The index of the tab in front.
    pub active: Option<usize>,
    pub search: SearchForm,
    pub results: Option<SearchResult>,
    pub search_error: Option<String>,
    pub searching: bool,
    /// Counts searches, so a result that arrives late is dropped.
    pub search_run: u64,
    pub dialog: Option<Dialog>,
    /// A line of feedback about the last explorer action.
    pub notice: Option<String>,
    /// The watch of the project folder; dropping it stops the watcher.
    pub watch: Option<ProjectWatch>,
    /// Set by the watcher's thread when the project changed; the window's tick reads and clears it.
    pub changed: Arc<AtomicBool>,
    /// Why the watcher stopped, set by its thread; the window shows it once.
    pub watch_error: Arc<Mutex<Option<String>>>,
    /// True while an explorer write runs; the dialog waits for it.
    pub writing: bool,
    /// Diagnostics reported for open source files by their language servers.
    pub diagnostics: Vec<Diagnostic>,
    /// Language server text shown beside the active file's status.
    pub language_status: Option<String>,
    /// Run and Debug panel state for the selected project.
    pub debug: FilesDebugState,
}

impl FilesState {
    /// Replaces diagnostics for one file, keeping other open files' diagnostics intact.
    pub fn set_diagnostics(&mut self, path: &str, diagnostics: Vec<Diagnostic>) {
        self.diagnostics
            .retain(|diagnostic| diagnostic.path != path);
        self.diagnostics
            .extend(diagnostics.into_iter().map(|mut diagnostic| {
                diagnostic.path = path.to_string();
                diagnostic
            }));
    }

    /// Removes diagnostics for a file whose tab was closed.
    pub fn clear_diagnostics(&mut self, path: &str) {
        self.diagnostics
            .retain(|diagnostic| diagnostic.path != path);
    }
}

/// Counts errors and warnings for the Files status bar.
pub fn diagnostics_counts(diagnostics: &[Diagnostic]) -> (usize, usize) {
    diagnostics
        .iter()
        .fold((0, 0), |(errors, warnings), diagnostic| {
            match diagnostic.severity {
                DiagnosticSeverity::Error => (errors + 1, warnings),
                DiagnosticSeverity::Warning => (errors, warnings + 1),
                DiagnosticSeverity::Information | DiagnosticSeverity::Hint => (errors, warnings),
            }
        })
}

/// State shown by the Files screen's Run and Debug panel.
#[derive(Default)]
pub struct FilesDebugState {
    /// Detected and saved configurations for the current folder.
    pub configs: Vec<dawsha_debug::model::RunConfig>,
    /// The chosen configuration id.
    pub selected: Option<String>,
    /// Warnings returned while detecting configurations.
    pub warnings: Vec<String>,
    /// Breakpoints saved for the current folder.
    pub breakpoints: Vec<(String, Vec<dawsha_debug::model::SourceBreakpoint>)>,
    /// The user-facing error from a configuration read or edit.
    pub error: Option<String>,
    /// Configuration text while adding or editing.
    pub config_name: String,
    /// Command text while adding or editing.
    pub config_command: String,
    /// Arguments text while adding or editing.
    pub config_args: String,
    /// Working folder text while adding or editing.
    pub config_cwd: String,
    /// The id being edited, if any.
    pub editing: Option<String>,
    /// A named configuration awaiting removal confirmation.
    pub removing: Option<(String, String)>,
    /// Whether the panel is loading project configuration data.
    pub loading: bool,
    /// Apps started from this panel, oldest first.
    pub apps: Vec<dawsha_debug::model::RunApp>,
    /// Output retained for the selected app.
    pub output: String,
    /// App and event sequence currently represented in the output view.
    pub output_key: Option<(String, u64)>,
    /// The current debug session, if one is open.
    pub session: Option<dawsha_debug::model::SessionSnapshot>,
    /// Stack frames for the paused session.
    pub stack: Vec<dawsha_debug::model::StackFrameInfo>,
    /// Variables grouped by scope for the selected frame.
    pub scopes: Vec<(
        dawsha_debug::model::ScopeInfo,
        Vec<dawsha_debug::model::VariableInfo>,
    )>,
    /// Expanded variable references.
    pub expanded: Vec<(i64, Vec<dawsha_debug::model::VariableInfo>)>,
    /// Expression being entered for evaluation.
    pub watch_text: String,
    /// Last watch result or error.
    pub watch_result: Option<String>,
    /// Exception filters saved for this checkout.
    pub exceptions: Vec<dawsha_debug::model::ExceptionFilter>,
    /// Project configuration waiting for trust approval.
    pub trust_prompt: Option<dawsha_debug::model::TrustPrompt>,
    /// Toolchain installation shown after a debugger was missing.
    pub missing_toolchain: Option<dawsha_debug::model::ToolchainStatus>,
    /// Toolchain installation progress text.
    pub install_progress: Option<String>,
    /// Current status for a run or debug start.
    pub starting: bool,
    /// Mode to resume after a project trust decision.
    pub pending_mode: Option<dawsha_debug::model::RunMode>,
    /// Configuration to resume after a debugger install.
    pub pending_config: Option<String>,
    /// Selected frame index in the current stack.
    pub selected_frame: Option<usize>,
}

impl FilesDebugState {
    /// Applies one service event without performing work on the window thread.
    pub fn apply_event(&mut self, event: dawsha_debug::model::DebugEvent) {
        use dawsha_debug::model::{DebugEvent, SessionState};
        match event {
            DebugEvent::Apps(apps) => {
                let next = apps.last().map(|app| app.id.as_str());
                if self
                    .output_key
                    .as_ref()
                    .is_some_and(|(id, _)| Some(id.as_str()) != next)
                {
                    self.output.clear();
                    self.output_key = None;
                }
                self.apps = apps;
            }
            DebugEvent::Output {
                app_id, text, seq, ..
            } if self.apps.last().is_some_and(|app| app.id == app_id)
                && self
                    .output_key
                    .as_ref()
                    .is_none_or(|(id, previous)| id != &app_id || seq > *previous) =>
            {
                self.output.push_str(&text);
                self.output_key = Some((app_id, seq));
                let excess = self.output.len().saturating_sub(400_000);
                if excess > 0 {
                    let boundary = self
                        .output
                        .char_indices()
                        .find(|(index, _)| *index >= excess)
                        .map(|(index, _)| index)
                        .unwrap_or(self.output.len());
                    self.output.drain(..boundary);
                }
            }
            DebugEvent::Session(session) => {
                if session.state == SessionState::Ended {
                    if self
                        .session
                        .as_ref()
                        .is_some_and(|current| current.id == session.id)
                    {
                        self.session = None;
                        self.stack.clear();
                        self.scopes.clear();
                        self.expanded.clear();
                    }
                } else {
                    self.session = Some(session);
                }
            }
            DebugEvent::Toolchain {
                state,
                percent,
                message,
                ..
            } => {
                self.install_progress = Some(match message {
                    Some(message) => message,
                    None => format!("{state:?}: {percent}%"),
                });
            }
            DebugEvent::Breakpoints { .. } | DebugEvent::Hot(_) | DebugEvent::Build { .. } => {}
            DebugEvent::Output { .. } => {}
        }
    }

    /// Toggles a 1-based breakpoint line while preserving other lines and file paths.
    pub fn toggle_breakpoint(&mut self, file: &str, line: usize) {
        if line == 0 {
            return;
        }
        let mut items = self
            .breakpoints
            .iter()
            .find(|(path, _)| path == file)
            .map(|(_, items)| items.clone())
            .unwrap_or_default();
        if items.iter().any(|item| item.line == line) {
            items.retain(|item| item.line != line);
        } else {
            items.push(dawsha_debug::model::SourceBreakpoint {
                line,
                enabled: true,
                condition: None,
                hit_condition: None,
                log_message: None,
            });
            items.sort_by_key(|item| item.line);
        }
        self.breakpoints.retain(|(path, _)| path != file);
        if !items.is_empty() {
            self.breakpoints.push((file.to_string(), items));
        }
    }
}

impl FilesState {
    /// Shows another project folder. Returns false, changing nothing, when it is the one already shown.
    pub fn set_folder(&mut self, folder: Option<String>) -> bool {
        if self.folder == folder {
            return false;
        }
        let show_ignored = self.show_ignored;
        let search = std::mem::take(&mut self.search);
        let run = self.search_run + 1;
        *self = Self {
            folder,
            show_ignored,
            mode: self.mode,
            search,
            search_run: run,
            changed: Arc::clone(&self.changed),
            watch_error: Arc::clone(&self.watch_error),
            ..Self::default()
        };
        true
    }

    /// Expands a folder that is closed, or closes one that is open.
    pub fn toggle_folder(&mut self, path: &str) {
        if !self.open_folders.remove(path) {
            self.open_folders.insert(path.to_string());
        }
    }

    /// Makes a row the selection.
    pub fn select(&mut self, path: &str) {
        self.selected = Some(path.to_string());
    }

    /// Flips whether git-ignored files show. Returns the new setting.
    pub fn toggle_ignored(&mut self) -> bool {
        self.show_ignored = !self.show_ignored;
        self.show_ignored
    }

    /// The explorer's rows for the listing as it is now.
    pub fn tree_rows(&self) -> Vec<TreeRow> {
        match &self.listing {
            Some(listing) => tree_rows(
                &listing.files,
                &listing.ignored,
                self.show_ignored,
                &self.open_folders,
            ),
            None => Vec::new(),
        }
    }

    /// Opens a file in a tab: the existing tab is brought to the front, or a new one is added while it loads.
    /// Returns the tab's index and whether the tab is new (the caller then reads the file).
    pub fn open_tab(&mut self, path: &str, line: Option<usize>) -> (usize, bool) {
        if let Some(index) = self.tabs.iter().position(|tab| tab.path == path) {
            if let Some(tab) = self.tabs.get_mut(index) {
                if line.is_some() {
                    tab.line = line;
                }
            }
            self.active = Some(index);
            return (index, false);
        }
        self.tabs.push(OpenTab {
            path: path.to_string(),
            body: TabBody::Loading,
            line,
        });
        let index = self.tabs.len() - 1;
        self.active = Some(index);
        (index, true)
    }

    /// Stores what a tab shows once its file was read. Does nothing when the tab was closed meanwhile.
    pub fn set_tab_body(&mut self, path: &str, body: TabBody) {
        if let Some(tab) = self.tabs.iter_mut().find(|tab| tab.path == path) {
            tab.body = body;
        }
    }

    /// Closes the tab at `index`. The tab in front stays in front; when it was the one closed, the tab
    /// that took its place (or the one before, at the end) comes forward.
    pub fn close_tab(&mut self, index: usize) {
        if index >= self.tabs.len() {
            return;
        }
        self.tabs.remove(index);
        self.active = match self.active {
            _ if self.tabs.is_empty() => None,
            Some(active) if active > index => Some(active - 1),
            Some(active) if active == index => Some(index.min(self.tabs.len() - 1)),
            other => other,
        };
    }

    /// The path of the tab in front.
    pub fn active_path(&self) -> Option<&str> {
        self.active
            .and_then(|index| self.tabs.get(index))
            .map(|tab| tab.path.as_str())
    }
}

/// The line above the search results: how many results there are, in how many files, and whether they were cut.
pub fn search_summary(result: &SearchResult) -> String {
    if result.total == 0 {
        return "No results.".to_string();
    }
    let shown: usize = result.files.iter().map(|file| file.matches.len()).sum();
    let files = format!(
        "{} file{}",
        result.files.len(),
        if result.files.len() == 1 { "" } else { "s" }
    );
    if result.truncated {
        return format!(
            "Showing the first {shown} of {} results in {files}. Narrow the search to see the rest.",
            result.total
        );
    }
    format!(
        "{shown} result{} in {files}",
        if shown == 1 { "" } else { "s" }
    )
}

/// Whether `path` is `folder` or sits inside it.
fn is_within(path: &str, folder: &str) -> bool {
    path == folder
        || path
            .strip_prefix(folder)
            .is_some_and(|rest| rest.starts_with('/'))
}

impl FilesState {
    /// Tabs whose file was moved or renamed follow it to its new path.
    pub fn follow_move(&mut self, from: &str, to: &str) {
        for tab in &mut self.tabs {
            if is_within(&tab.path, from) {
                let rest = tab.path.get(from.len()..).unwrap_or_default();
                tab.path = format!("{to}{rest}");
            }
        }
    }

    /// Closes the tabs of a file, or of every file inside a folder, that was deleted.
    pub fn forget_path(&mut self, path: &str) {
        let mut index = self.tabs.len();
        while index > 0 {
            index -= 1;
            if is_within(&self.tabs[index].path, path) {
                self.close_tab(index);
            }
        }
    }
}

/// One of the find-in-files switches.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum SearchOption {
    MatchCase,
    WholeWord,
    Regex,
}

/// What a finished explorer write changed, so the window can follow it.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Written {
    Created(String),
    Moved { from: String, to: String },
    Deleted(String),
}

/// A completed read of detected configs, warnings, and saved breakpoint lists.
pub type DebugLoad = Result<
    (
        Vec<dawsha_debug::model::RunConfig>,
        Vec<String>,
        Vec<(String, Vec<dawsha_debug::model::SourceBreakpoint>)>,
        Vec<dawsha_debug::model::ExceptionFilter>,
    ),
    String,
>;

/// A message of the Files layout.
#[derive(Debug, Clone)]
pub enum FilesMsg {
    /// The listing of a folder came back; it is dropped when the folder is no longer the one shown.
    Listed(String, Result<ExplorerListing, String>),
    /// Reads the listing again.
    Refresh,
    ToggleFolder(String),
    Select(String),
    /// Opens a file in a tab (from the tree or a search hit, at a line).
    Open(String, Option<usize>),
    ToggleIgnored,
    SetMode(FilesMode),
    ActivateTab(usize),
    CloseTab(usize),
    /// The file of a tab was read.
    Viewed(String, Result<ViewFile, String>),
    SearchText(String),
    SearchIncludeText(String),
    SearchToggle(SearchOption),
    /// Runs the search with the form as it is.
    SearchSubmit,
    /// A search came back; `run` is the search it answers.
    SearchDone(u64, Result<SearchResult, String>),
    AskNew(EntryKind),
    AskRename(String),
    AskMove(String),
    AskDelete(String, EntryKind),
    /// The text of the name or destination box of the open dialog.
    DialogText(String),
    DialogConfirm,
    DialogCancel,
    /// Read configurations and breakpoints for the shown project.
    DebugRead,
    /// Configuration detection finished.
    DebugLoaded(String, DebugLoad),
    /// The selected run configuration changed.
    DebugSelect(String),
    /// Open a blank custom configuration form.
    DebugAdd,
    /// Open the selected configuration for editing.
    DebugEdit,
    /// Ask to remove the named configuration.
    DebugAskRemove(String),
    /// Confirm configuration removal.
    DebugConfirmRemove,
    /// Cancel configuration removal.
    DebugCancelRemove,
    /// A configuration form field changed.
    DebugConfigField(&'static str, String),
    /// Save the configuration form.
    DebugSave,
    /// Toggle a breakpoint at a project's file and line.
    DebugToggleBreakpoint(String, usize),
    /// Remove a breakpoint from the panel.
    DebugRemoveBreakpoint(String, usize),
    /// A configuration or breakpoint write finished.
    DebugChanged(String, Result<(), String>),
    /// Starts the selected configuration in run mode.
    DebugRun,
    /// Starts the selected configuration under the debugger.
    DebugStart,
    /// Stops the latest app started from the panel.
    DebugStop,
    /// Restarts the latest app started from the panel.
    DebugRestart,
    /// A run or restart returned from the service.
    DebugOutcome(Result<dawsha_debug::model::RunOutcome, String>),
    /// A debugger service event arrived through the channel.
    DebugEvent(dawsha_debug::model::DebugEvent),
    /// A batch drained from the debugger service event channel.
    DebugEvents(Vec<dawsha_debug::model::DebugEvent>),
    /// A paused call stack was loaded.
    DebugStackLoaded(String, Result<dawsha_debug::model::StackPage, String>),
    /// Scopes for the selected frame arrived.
    DebugScopesLoaded(
        String,
        usize,
        Result<Vec<dawsha_debug::model::ScopeInfo>, String>,
    ),
    /// Variables for a scope arrived.
    DebugVariablesLoaded(
        String,
        i64,
        Result<dawsha_debug::model::VariablePage, String>,
    ),
    /// An expanded variable's children arrived.
    DebugExpandedLoaded(
        String,
        i64,
        Result<dawsha_debug::model::VariablePage, String>,
    ),
    /// A watch expression result arrived.
    DebugEvaluated(String, Result<dawsha_debug::model::EvalResult, String>),
    /// Polls the service event channel.
    DebugPoll,
    /// Approves the project configuration shown in the trust prompt.
    DebugTrust,
    /// Dismisses the project configuration trust prompt.
    DebugTrustCancel,
    /// Installs the missing debugger toolchain.
    DebugInstall,
    /// A debugger toolchain installation finished.
    DebugInstallDone(Result<(), String>),
    /// Cancels an active debugger toolchain install.
    DebugInstallCancel,
    /// Controls the active debug session.
    DebugControl(dawsha_debug::model::DebugControl),
    /// Selects a paused stack frame.
    DebugFrame(usize),
    /// Loads a scope's variables.
    DebugScope(i64),
    /// Expands a variable reference.
    DebugExpand(i64),
    /// Changes the watch expression.
    DebugWatchText(String),
    /// Evaluates the watch expression.
    DebugEvaluate,
    /// Toggles an exception filter.
    DebugException(String),
    /// An explorer write finished, or was refused with the reason.
    Written(Result<Written, String>),
    DismissNotice,
    /// A language server reported diagnostics for one open file.
    NavigationDiagnostics(String, Vec<Diagnostic>),
    /// A language server changed its state for the active file.
    NavigationState(Option<String>),
}

/// One diagnostic shown in the Files Problems list.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Diagnostic {
    /// Project-relative file path.
    pub path: String,
    /// One-based source line.
    pub line: usize,
    /// Severity shown in the list.
    pub severity: DiagnosticSeverity,
    /// Message reported by the language server.
    pub message: String,
}

/// The diagnostic severity displayed in the Files Problems list.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum DiagnosticSeverity {
    /// An error reported by a language server.
    Error,
    /// A warning reported by a language server.
    Warning,
    /// An informational report.
    Information,
    /// A hint reported by a language server.
    Hint,
}
