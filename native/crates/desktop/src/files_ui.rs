//! The Files view's state: the project it shows, the explorer's folders and selection, the open tabs, the search form and
//! its results, and the explorer dialogs. Pure, so the changes are tested without a window; the reads and writes that
//! feed them are in `app::files`.

mod profiler;
mod scm_panel;
mod side_tools;
mod testing;
pub use profiler::{
    HotSort, ProfilerConfirm, ProfilerState, ProfilerTab, ProfilerWork, COUNTER_POINTS,
};
pub use scm_panel::{
    letter_code, CommitDraft, ImagePair, ImageView, ReviewFile, ReviewGroup, ReviewSession,
    ScmMenu, ScmPanel, ScmUi,
};
pub use side_tools::{DepsTab, PrTab, ToolTabMsg};
pub use testing::{Node as TestNode, Status as TestStatus, TestingState};

use crate::app::files::editor::EditorDocument;
use crate::files_load::{DiskSeen, DiskStamp, SaveFailure, Saved, ViewFile};
use crate::files_tree::{tree_rows, TreeRow};
use dawsha_files::{EntryKind, ExplorerListing, ProjectWatch, SearchRequest, SearchResult};
use std::collections::HashSet;
use std::sync::atomic::AtomicBool;
use std::sync::{Arc, Mutex};

/// The height of one line of the viewer, in pixels; a search hit scrolls by it.
pub const LINE_HEIGHT: f32 = 22.0;

/// The id of the viewer's scrollable, so a search hit can scroll it to its line.
pub fn viewer_id() -> iced::widget::Id {
    iced::widget::Id::new("files-viewer")
}

/// The branch menu's find-or-create field.
pub fn branch_field_id() -> iced::widget::Id {
    iced::widget::Id::new("files-branch-find")
}

/// The project tree filter's focus target for Ctrl+P.
pub fn file_filter_id() -> iced::widget::Id {
    iced::widget::Id::new("files-project-filter")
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
    /// Discovered tests and their latest results.
    Tests,
    /// .NET counters, traces and heap snapshots.
    Profiler,
    /// Source control and changed files.
    SourceControl,
    /// Saved versions of the active file.
    History,
    /// Project configuration values and their source files.
    Config,
    /// Checkouts of the current project.
    Workspaces,
    /// Search saved session timelines.
    Timelines,
}

/// The native panel shown below the file editor.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub enum FilesBottomPanel {
    /// Run output and debugger controls.
    #[default]
    Run,
    /// Language server and build diagnostics.
    Problems,
    /// Project configuration.
    Config,
    /// Outdated packages.
    Dependencies,
    /// The current branch's pull request.
    PullRequest,
    /// Discovered tests and their latest results.
    TestResults,
    /// A local development server's page, in the built-in browser.
    Browser,
}

/// The content shown in the Files inspector.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub enum FilesInspectorTab {
    /// Symbols in the active source file when available.
    #[default]
    Outline,
    /// The active file's local and Git history.
    Activity,
}

/// Which Files column separator is being dragged.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum FilesSplitter {
    /// Explorer and editor separator.
    Explorer,
    /// Editor and inspector separator.
    Inspector,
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
    /// The one-based column a file link opened the tab at.
    pub column: Option<usize>,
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

/// The question asked when the disk no longer holds what a document was read from.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct DiskDialog {
    pub path: String,
    /// The disk content the question is about, or None when the file was deleted.
    pub seen: Option<DiskStamp>,
}

/// The user's answer to [`DiskDialog`].
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum DiskChoice {
    Reload,
    Overwrite,
    Merge,
    Cancel,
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
    /// Files view state retained for folders that are not currently shown.
    pub folder_states: std::collections::HashMap<String, Box<FilesState>>,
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
    /// Text used to filter the visible project tree.
    pub file_filter: String,
    /// Whether the Go to file picker is open.
    pub go_to_open: bool,
    /// Search text in the Go to file picker.
    pub go_to_query: String,
    /// Bounded file results prepared when the picker query changes.
    pub go_to_results: Vec<String>,
    /// Whether git-ignored files are shown in the tree.
    pub show_ignored: bool,
    /// Whether the Changes section is expanded.
    pub changes_section_open: bool,
    /// Whether the project tree is expanded; None uses the expanded default.
    pub project_section_open: Option<bool>,
    /// Whether the Open in sessions section is expanded.
    pub open_sessions_section_open: bool,
    /// Files written by the project's open agent sessions.
    pub open_session_files: Vec<OpenSessionFile>,
    /// Whether the open-session records are being read.
    pub open_sessions_loading: bool,
    /// Why the open-session records could not be read.
    pub open_sessions_error: Option<String>,
    /// The current open-session read number.
    pub open_sessions_run: u64,
    /// Outline symbols for the active file.
    pub outline_symbols: Vec<OutlineSymbol>,
    /// Whether the active file's outline is loading.
    pub outline_loading: bool,
    /// Why the active file's outline could not be loaded.
    pub outline_error: Option<String>,
    /// The active path and request number for the latest outline query.
    pub outline_request: Option<(String, u64)>,
    /// Increasing number used to ignore late outline answers.
    pub outline_request_number: u64,
    pub mode: FilesMode,
    /// Selected panel tab below the editor.
    pub bottom_panel: FilesBottomPanel,
    /// The Dependencies tab.
    pub deps: DepsTab,
    /// The Pull request tab.
    pub pr: PrTab,
    /// Where the list of sessions for the feedback is open.
    pub pr_send_menu: Option<iced::Point>,
    /// The bottom panel tabs that did not fit, while their list is open.
    pub tabs_menu: Option<(iced::Point, Vec<FilesBottomPanel>)>,
    /// Whether the bottom panel body is expanded.
    pub bottom_panel_open: bool,
    /// The preferred expanded panel height.
    pub bottom_panel_height: f32,
    /// Cursor y and panel height when a drag began.
    pub bottom_panel_drag_start: Option<(f32, f32)>,
    /// Saved explorer and inspector widths.
    pub explorer_width: f32,
    pub inspector_width: f32,
    /// Splitter, cursor x and both widths captured when a column drag began.
    pub column_drag_start: Option<(FilesSplitter, f32, f32, f32)>,
    /// The selected right inspector tab.
    pub inspector_tab: FilesInspectorTab,
    /// Whether the right inspector is hidden.
    pub inspector_hidden: bool,
    /// Whether the status bar's encoding chooser is open.
    pub encoding_menu_open: bool,
    /// Whether the path bar's more menu is open.
    pub path_menu_open: bool,
    pub tabs: Vec<OpenTab>,
    /// The Preview / Source choice and the built pages of the tabs.
    pub previews: crate::app::files::preview::Previews,
    /// The tab under the pointer, and the one being dragged.
    pub tab_hover: Option<usize>,
    pub tab_drag: Option<usize>,
    /// A file open requested before the project's folder listing arrived.
    pub pending_open: Option<(String, Option<usize>, Option<usize>)>,
    /// The editable document for each loaded text tab.
    pub editors: std::collections::HashMap<String, EditorDocument>,
    /// Request number for the most recent reopen-with-encoding read.
    pub encoding_request_number: u64,
    /// Expected document stamp and request number for each pending encoding read.
    pub encoding_requests: std::collections::HashMap<String, (crate::files_load::DiskStamp, u64)>,
    /// The index of the tab in front.
    pub active: Option<usize>,
    /// Whether keyboard input belongs to the active editor tab.
    pub editor_focus: bool,
    /// A tab to close after its requested save succeeds.
    pub close_after_save: Option<String>,
    /// Whether the active editor's find and replace strip is open.
    pub find_open: bool,
    /// Current editor find query.
    pub find_query: String,
    /// Current editor replacement text.
    pub find_replacement: String,
    /// The offset where an editor mouse drag began.
    pub editor_drag_anchor: Option<usize>,
    /// The editor's menus, find switches and marks.
    pub editor_ui: crate::app::files::editor_actions::EditorUi,
    /// The explorer row menu, when open.
    pub row_menu: Option<RowMenu>,
    /// The open picker at the top of the explorer.
    pub location_menu: Option<LocationMenu>,
    /// Where the open picker was asked for.
    pub location_at: iced::Point,
    /// The tab a single click opened, which the next single click takes over.
    pub preview_tab: Option<String>,
    /// The last row clicked for a preview, to tell a double click.
    pub preview_click: Option<(String, std::time::Instant)>,
    /// Current keyboard modifiers, used because iced mouse-area presses omit them.
    pub editor_modifiers: iced::keyboard::Modifiers,
    /// The latest edit time, for splitting undo groups after a typing pause.
    pub last_editor_input: Option<std::time::Instant>,
    pub search: SearchForm,
    pub results: Option<SearchResult>,
    pub search_error: Option<String>,
    pub searching: bool,
    /// Counts searches, so a result that arrives late is dropped.
    pub search_run: u64,
    pub dialog: Option<Dialog>,
    /// A dirty tab waiting for Save, Don't save, or Cancel before closing.
    pub close_confirmation: Option<String>,
    /// A file changed or deleted on disk, waiting for the user's choice.
    pub disk_dialog: Option<DiskDialog>,
    /// A line of feedback about the last explorer action.
    pub notice: Option<String>,
    /// The latest "Ask agent" collection request; late results are ignored.
    pub ask_agent_run: u64,
    /// Increasing id for Explorer and editor launch requests.
    pub action_request_number: u64,
    /// Local and committed versions shown in the History pane.
    pub history: LocalHistoryState,
    /// Config files and values for the current checkout.
    pub config: ConfigPaneState,
    /// Git worktrees available to the current checkout.
    pub workspaces: WorkspacesState,
    /// Saved timeline search and export state.
    pub timeline: TimelineSearchState,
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
    /// Diagnostics contributed by the most recent run build.
    pub build_diagnostics: Vec<Diagnostic>,
    /// Language server text shown beside the active file's status.
    pub language_status: Option<String>,
    /// Whether the active language server can be installed through its supported toolchain.
    pub language_can_install: bool,
    /// Project folder and request id for a language server installation.
    pub language_install: Option<(u64, String)>,
    /// The project and file whose language server restart is running.
    pub language_restart: Option<(u64, String, String)>,
    /// Stale callers scan currently running for a project folder.
    pub stale_callers_request: Option<(u64, String)>,
    /// Latest stale callers report shown over the editor.
    pub stale_callers: Option<dawsha_lsp::stale_callers::StaleReport>,
    /// Search text for the stale callers result list.
    pub stale_callers_query: String,
    /// Project TypeScript candidate and whether this exact file has been approved.
    pub workspace_typescript: Option<WorkspaceTypescriptStatus>,
    /// Project folder currently being checked for its own TypeScript server.
    pub workspace_typescript_checked: Option<String>,
    /// Project folder whose TypeScript status read is still running.
    pub workspace_typescript_read_pending: Option<String>,
    /// Folder awaiting explicit approval to execute its TypeScript server.
    pub workspace_typescript_prompt: Option<String>,
    /// Approval operation currently in flight: id, folder and requested state.
    pub workspace_typescript_action: Option<(u64, String, bool)>,
    /// Code navigation results shown over the editor.
    pub nav_panel: Option<crate::app::files::nav::NavPanel>,
    /// Request id of a code navigation query currently running in a worker.
    pub nav_request_id: Option<u64>,
    /// Becomes true after a navigation query has taken longer than its quiet delay.
    pub nav_lookup_visible: bool,
    /// When the current navigation query started.
    pub nav_lookup_started: Option<std::time::Instant>,
    /// Exact editor text the running query was based on.
    pub nav_request_text: Option<String>,
    /// Back and forward locations created by code navigation jumps.
    pub nav_history: crate::app::files::nav_history::History,
    /// Hover card text shown over the editor after a pointer rest.
    pub nav_hover: Option<(String, String)>,
    /// Last word under the pointer and when its hover delay started.
    pub nav_hover_due: Option<(String, usize, std::time::Instant)>,
    /// Whether Ctrl+K is waiting for the hover shortcut's second key.
    pub nav_ctrl_k: bool,
    /// The active symbol rename prompt and its latest file preview.
    pub nav_rename: Option<crate::app::files::nav_rename::RenamePreview>,
    /// Last text sent to the language server for each open editor tab.
    pub navigation_text: std::collections::HashMap<String, (String, i64)>,
    /// Run and Debug panel state for the selected project.
    pub debug: FilesDebugState,
    /// Discovered tests and their latest results.
    pub testing: TestingState,
    /// The .NET profiler tools and saved results.
    pub profiler: ProfilerState,
    /// Source control status and controls for this project.
    pub scm: ScmState,
    /// The finder, tab menus, marked rows and the side editor.
    pub shell: crate::files_shell::ShellState,
}

/// One project file written by one or more open sessions.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct OpenSessionFile {
    /// Project relative file path.
    pub path: String,
    /// Session names that wrote this file.
    pub sessions: Vec<String>,
}

/// One language-service symbol shown in the Files outline.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct OutlineSymbol {
    /// The symbol name.
    pub name: String,
    /// A short kind label from the language server.
    pub kind: String,
    /// One-based source line.
    pub line: usize,
    /// Nesting level in the symbol tree.
    pub depth: usize,
}

/// The local History panel's versions, selected text, compare rows, and restore question.
#[derive(Default)]
pub struct LocalHistoryState {
    /// Versions of the active file, newest first.
    pub versions: Vec<dawsha_files::HistoryVersion>,
    /// The selected saved version id.
    pub selected: Option<String>,
    /// The text of the selected version after it is read.
    pub text: Option<String>,
    /// File and request that produced the displayed text.
    pub text_request: Option<HistoryRequest>,
    /// A read or list error to show in the panel.
    pub error: Option<String>,
    /// Why the file's Git commits could not be read, shown with a retry.
    pub commits_error: Option<String>,
    /// The folder and file the list was last asked for.
    pub requested: Option<(String, String)>,
    /// Diff lines comparing the selected version with the current buffer.
    pub comparison: Vec<(bool, String)>,
    /// Id of the selected comparison target, with `now` representing the current buffer.
    pub comparison_target: Option<String>,
    /// The version id waiting for restore confirmation.
    pub confirm_restore: Option<String>,
    /// File, version, and request captured when restore was confirmed.
    pub restore_request: Option<HistoryRequest>,
    /// Increasing request number used to reject late worker answers.
    pub request_number: u64,
    /// Latest list request, if one is still relevant.
    pub list_request: Option<HistoryRequest>,
    /// Latest selected version read request, if one is still relevant.
    pub read_request: Option<HistoryRequest>,
    /// Latest comparison read request, if one is still relevant.
    pub compare_request: Option<HistoryRequest>,
}

/// Identifies one local history request and the file/version it belongs to.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct HistoryRequest {
    /// Canonical project root captured when the request started.
    pub folder: String,
    /// Relative file path captured when the request started.
    pub path: String,
    /// Version id, or an empty string for a list request.
    pub id: String,
    /// Monotonic number within the history panel state.
    pub number: u64,
}

/// Identifies an encoding read and the document version it may replace.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct EncodingReadRequest {
    /// The tab path that started the read.
    pub path: String,
    /// Disk version captured before the worker started.
    pub stamp: crate::files_load::DiskStamp,
    /// Monotonic encoding-read number.
    pub number: u64,
}

/// The Files Config pane's loaded files and revealed values.
#[derive(Default)]
pub struct ConfigPaneState {
    /// Discovered config files.
    pub files: Vec<crate::file_config::ConfigFile>,
    /// Why config files could not be listed.
    pub error: Option<String>,
    /// Values the user explicitly revealed, keyed by source path and line.
    pub revealed: std::collections::HashMap<(String, usize), String>,
    /// Selected config environment, or empty for base files only.
    pub environment: String,
    /// Case-insensitive key filter.
    pub filter: String,
}

/// One Git checkout as exposed by `git worktree list --porcelain`.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct CheckoutEntry {
    /// Canonical checkout folder, or its Git path when unavailable.
    pub folder: String,
    /// Branch name, when attached.
    pub branch: String,
    /// HEAD commit identifier.
    pub head: String,
    /// Whether HEAD is detached.
    pub detached: bool,
    /// Whether Git marked the entry prunable or its folder is missing.
    pub unavailable: bool,
    /// Whether this is the first checkout Git reported.
    pub main: bool,
    /// Whether Git marked the checkout locked.
    pub locked: bool,
}

/// Checkouts found for the current project.
#[derive(Default)]
pub struct WorkspacesState {
    /// Listed Git worktrees.
    pub entries: Vec<CheckoutEntry>,
    /// Whether the current folder is a Git checkout.
    pub git: bool,
    /// Why worktrees could not be listed.
    pub error: Option<String>,
    /// The checkouts with changes, read when a menu that lists them opens.
    pub changed: Vec<String>,
}

/// What detecting a project's run configurations found.
#[derive(Debug, Clone)]
pub struct DebugFound {
    /// Detected and saved configurations.
    pub configs: Vec<dawsha_debug::model::RunConfig>,
    /// Warnings raised while reading project files.
    pub warnings: Vec<String>,
    /// The remembered configuration, or the first one.
    pub selected: Option<String>,
}

/// Saved timeline search query, results and export status.
pub struct TimelineSearchState {
    /// Search text.
    pub query: String,
    /// Event kind filter.
    pub filter: dawsha_timeline::TimelineFilter,
    /// Optional session agent filter.
    pub agent: Option<dawsha_agents::scan::Agent>,
    /// Limits a search to the current Files folder when available.
    pub current_project_only: bool,
    /// Last search result.
    pub report: Option<crate::timeline_tools::TimelineSearchReport>,
    /// Whether a search is running.
    pub loading: bool,
    /// Why the last search failed.
    pub error: Option<String>,
    /// Result of the last export.
    pub notice: Option<String>,
    /// Keeps a slower previous search from replacing newer results.
    pub generation: u64,
    /// Cancels the current search when a newer search starts.
    pub search_cancel: Option<std::sync::Arc<std::sync::atomic::AtomicBool>>,
}

impl Default for TimelineSearchState {
    fn default() -> Self {
        Self {
            query: String::new(),
            filter: dawsha_timeline::TimelineFilter::All,
            agent: None,
            current_project_only: false,
            report: None,
            loading: false,
            error: None,
            notice: None,
            generation: 0,
            search_cancel: None,
        }
    }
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

    /// Returns the names of dirty documents in this folder and every retained folder.
    pub fn dirty_paths(&self) -> Vec<String> {
        let mut entries = Vec::new();
        self.collect_dirty_paths(&mut entries);
        let multiple_folders = entries
            .iter()
            .map(|(folder, _)| folder)
            .collect::<std::collections::HashSet<_>>()
            .len()
            > 1;
        let mut paths = entries
            .into_iter()
            .map(|(folder, path)| {
                if multiple_folders {
                    format!("{folder} — {path}")
                } else {
                    path
                }
            })
            .collect::<Vec<_>>();
        paths.sort();
        paths
    }

    /// The files with unsaved edits, as full paths.
    pub fn dirty_files(&self) -> Vec<String> {
        let mut entries = Vec::new();
        self.collect_dirty_paths(&mut entries);
        entries
            .into_iter()
            .map(|(folder, path)| format!("{folder}\\{path}"))
            .collect()
    }

    fn collect_dirty_paths(&self, paths: &mut Vec<(String, String)>) {
        let folder = self.folder.as_deref().unwrap_or_default().to_string();
        paths.extend(
            self.editors
                .values()
                .filter(|document| document.is_dirty())
                .map(|document| (folder.clone(), document.path.clone())),
        );
        for state in self.folder_states.values() {
            state.collect_dirty_paths(paths);
        }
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
    /// Whether the run bar's configuration picker is open.
    pub picker_open: bool,
    /// What is typed in the picker's search box.
    pub picker_query: String,
    /// Whether configurations are being detected off the window's thread.
    pub detecting: bool,
    /// Whether the files changed while they were being detected.
    pub detect_again: bool,
    /// Whether the form for a new configuration is open.
    pub adding: bool,
    /// Detected and saved configurations for the current folder.
    pub configs: Vec<dawsha_debug::model::RunConfig>,
    /// The chosen configuration id.
    pub selected: Option<String>,
    /// Warnings returned while detecting configurations.
    pub warnings: Vec<String>,
    /// Debugger toolchains and their installed status.
    pub toolchains: Vec<dawsha_debug::model::ToolchainStatus>,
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
    /// The port and listener reported by the latest failed start.
    pub port_failure: Option<(u16, Option<dawsha_debug::model::PortOwner>)>,
    /// Whether the named port owner is awaiting confirmation.
    pub confirm_stop_owner: bool,
    /// Whether stopping all project apps is awaiting confirmation.
    pub confirm_stop_all: bool,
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
    /// Whether this project's saved breakpoints were asked for, and whether they arrived.
    pub asked: bool,
    pub loaded: bool,
    /// The line whose breakpoint menu is open (file, one-based line, where).
    pub line_menu: Option<(String, usize, iced::Point)>,
    /// The breakpoint detail being written.
    pub prompt: Option<crate::app::files::breakpoints::Prompt>,
    /// Whether removing every breakpoint awaits confirmation.
    pub confirm_remove_all: bool,
    /// The lines of open files as their breakpoints last saw them.
    pub seen: std::collections::HashMap<(String, String), crate::app::files::breakpoints::Seen>,
    /// The app whose output is shown; the latest when none is chosen.
    pub output_app: Option<String>,
    /// Whether the run bar's list of running apps is open.
    pub running_open: bool,
    /// Apps whose "Restart to apply" was put off.
    pub restart_later: HashSet<String>,
    /// The latest Hot Reload report.
    pub hot: Option<dawsha_debug::model::HotReloadEvent>,
}

impl FilesDebugState {
    /// Applies one service event without performing work on the window thread.
    pub fn apply_event(&mut self, event: dawsha_debug::model::DebugEvent) {
        use dawsha_debug::model::{DebugEvent, SessionState};
        match event {
            DebugEvent::Apps(apps) => {
                if !apps
                    .iter()
                    .any(|app| Some(&app.id) == self.output_app.as_ref())
                {
                    self.output_app = None;
                }
                self.restart_later
                    .retain(|id| apps.iter().any(|app| app.id == *id && app.restart_needed));
                if apps
                    .iter()
                    .all(|app| app.mode != dawsha_debug::model::RunMode::Hot)
                {
                    self.hot = None;
                }
                let next = self
                    .output_app
                    .as_deref()
                    .or(apps.last().map(|app| app.id.as_str()));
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
            } if self
                .output_app
                .as_ref()
                .or(self.apps.last().map(|app| &app.id))
                == Some(&app_id)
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
            DebugEvent::Hot(report) => self.hot = Some(report),
            DebugEvent::Breakpoints { .. } | DebugEvent::Build { .. } => {}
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

/// Source control status and controls for the Files screen.
#[derive(Debug, Clone, Default)]
pub struct ScmState {
    /// Whether a worker is refreshing or changing the repository.
    pub busy: bool,
    /// Current repository status, when the project is a Git repository.
    pub status: Option<dawsha_git::RepoStatus>,
    /// The selected project relative path.
    pub selected: Option<String>,
    /// Diff text for the selected file.
    pub diff: Option<ScmDiff>,
    /// Whether the diff shows the two versions next to each other instead of in one column.
    pub side_by_side: bool,
    /// Commit message text.
    pub commit_message: String,
    /// Feedback from the latest action.
    pub notice: Option<String>,
    /// File awaiting discard confirmation.
    pub discard: Option<String>,
    /// The ticked files awaiting one discard confirmation.
    pub discard_many: Option<Vec<String>>,
    /// Replacement text for the replace-in-files preview.
    pub replacement: String,
    /// Files and ranges that the replacement would change.
    pub replace_preview: Option<dawsha_files::ReplacePreview>,
    /// An open conflict merge with one choice slot per conflict.
    pub conflict: Option<ScmConflict>,
    /// Branches returned by the latest branch request.
    pub branches: Vec<ScmBranch>,
    /// Branch name entered for switch or create.
    pub branch_name: String,
    /// Branch waiting for the user's confirmation to stash and switch.
    pub pending_switch: Option<ScmBranch>,
    /// Hunk waiting for a revert confirmation.
    pub pending_hunk: Option<(String, ScmHunk)>,
    /// Commits touching the selected file.
    pub history: Vec<crate::app::files::history::FileCommit>,
    /// Metadata and snapshot for the selected historical commit.
    pub commit_detail: Option<crate::app::files::history::FileCommitDetails>,
    /// Requested commit for late-response filtering.
    pub selected_commit: Option<String>,
    /// Whether file history is loading.
    pub history_busy: bool,
    /// Snapshot recorded for session-since comparisons.
    pub baseline: Option<dawsha_git::SessionBaseline>,
    /// Session whose baseline is currently shown.
    pub baseline_session: Option<(dawsha_core::ids::SessionId, u64)>,
    /// Files changed after the recorded baseline.
    pub since_status: Option<dawsha_git::RepoStatus>,
    /// Selected file diff against the session baseline.
    pub since_diff: Option<ScmDiff>,
    /// Path whose session baseline diff is displayed.
    pub since_selected: Option<String>,
    /// Whether the baseline or session status worker is running.
    pub baseline_busy: bool,
    /// Merge-base image bytes loaded for the active image path.
    pub image_base: Option<(String, Vec<u8>)>,
    /// Active image base request path for late-result filtering.
    pub image_base_loading: Option<String>,
    /// Whether the dirty-switch dialog includes new files in the stash.
    pub switch_untracked: bool,
    /// Bounded report shown in the branch guard and dirty report section.
    pub dirty_report: Option<crate::app::files::git_extras::DirtyReport>,
    /// New folders that can be added to the root .gitignore.
    pub untracked_folders: Vec<crate::app::files::git_extras::UntrackedFolder>,
    /// The screen's ticks, pop-ups, dialogs and image comparison.
    pub panel: ScmPanel,
}

/// One local or remote Git branch shown in the source control picker.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ScmBranch {
    /// Branch name as Git reports it, including the remote for remote branches.
    pub name: String,
    /// Whether this branch is a remote tracking ref.
    pub remote: bool,
    /// Whether this is the checked out local branch.
    pub current: bool,
    /// When its last commit was made, in seconds; zero when unknown.
    pub date: u64,
}

impl FilesState {
    /// Whether `folder` is the folder shown, however either path is written.
    pub fn is_folder(&self, folder: &str) -> bool {
        self.folder
            .as_deref()
            .is_some_and(|shown| same_folder(Some(shown), Some(folder)))
    }

    /// Whether `folder` names the same folder this state currently shows.
    pub fn shows_folder(&self, folder: Option<&str>) -> bool {
        same_folder(self.folder.as_deref(), folder)
    }

    /// Shows another project folder. Returns false, changing nothing, when it is the one already shown.
    /// Each project keeps its own state; what belongs to the window goes along to the next one.
    pub fn set_folder(&mut self, folder: Option<String>) -> bool {
        if same_folder(self.folder.as_deref(), folder.as_deref()) {
            return false;
        }
        let mut folders = std::mem::take(&mut self.folder_states);
        let mut previous = std::mem::take(self);
        folders.retain(|_, state| state.should_retain_when_hidden());
        let mut next = folder
            .as_deref()
            .and_then(|wanted| hidden_key(&folders, wanted))
            .and_then(|key| folders.remove(&key))
            .map_or_else(|| previous.fresh(), |state| *state);
        if previous.folder.is_none() && next.pending_open.is_none() {
            next.pending_open = previous.pending_open.take();
        }
        previous.hand_window_to(&mut next);
        next.folder = next.folder.take().or(folder);
        if previous.should_retain_when_hidden() {
            if let Some(key) = previous.folder.as_deref().map(folder_key) {
                folders.insert(key, Box::new(previous));
            }
        }
        next.folder_states = folders;
        *self = next;
        true
    }

    /// The retained state of a project that is not shown.
    pub fn hidden_state_mut(&mut self, folder: &str) -> Option<&mut FilesState> {
        let key = hidden_key(&self.folder_states, folder)?;
        self.folder_states.get_mut(&key).map(|state| state.as_mut())
    }

    /// The retained state of a project that is not shown, to read.
    pub fn hidden_state(&self, folder: &str) -> Option<&FilesState> {
        let key = hidden_key(&self.folder_states, folder)?;
        self.folder_states.get(&key).map(|state| state.as_ref())
    }

    /// Puts a hidden project's state in front for one background answer, without touching the shown
    /// one. Returns the shown state, to be given back to `return_folder`; None when nothing is retained.
    pub fn borrow_folder(&mut self, folder: &str) -> Option<FilesState> {
        let key = hidden_key(&self.folder_states, folder)?;
        let mut borrowed = *self.folder_states.remove(&key)?;
        borrowed.folder_states = std::mem::take(&mut self.folder_states);
        self.hand_window_to(&mut borrowed);
        Some(std::mem::replace(self, borrowed))
    }

    /// Ends a `borrow_folder`: the shown state comes back and the borrowed one is retained again.
    pub fn return_folder(&mut self, shown: FilesState) {
        let mut borrowed = std::mem::replace(self, shown);
        let mut folders = std::mem::take(&mut borrowed.folder_states);
        if let Some(key) = borrowed.folder.as_deref().map(folder_key) {
            folders.insert(key, Box::new(borrowed));
        }
        self.folder_states = folders;
    }

    /// A state for a project not seen yet. Request numbers keep rising so old answers stay old.
    fn fresh(&self) -> Self {
        Self {
            search_run: self.search_run.saturating_add(1),
            open_sessions_run: self.open_sessions_run.saturating_add(1),
            action_request_number: self.action_request_number.saturating_add(1),
            outline_request_number: self.outline_request_number.saturating_add(1),
            encoding_request_number: self.encoding_request_number.saturating_add(1),
            ..Self::default()
        }
    }

    /// Copies what belongs to the window, not to a project.
    fn hand_window_to(&mut self, next: &mut Self) {
        next.show_ignored = self.show_ignored;
        next.mode = self.mode;
        next.bottom_panel = self.bottom_panel;
        next.bottom_panel_open = self.bottom_panel_open;
        next.bottom_panel_height = self.bottom_panel_height;
        next.bottom_panel_drag_start = self.bottom_panel_drag_start;
        next.explorer_width = self.explorer_width;
        next.inspector_width = self.inspector_width;
        next.column_drag_start = self.column_drag_start;
        next.inspector_tab = self.inspector_tab;
        next.inspector_hidden = self.inspector_hidden;
        next.shell.explorer_hidden = self.shell.explorer_hidden;
        next.shell.follow = self.shell.follow;
        // A half-typed comment travels along, so it can be saved for the checkout it was written in.
        next.scm.panel.editing = self.scm.panel.editing.take();
    }

    fn should_retain_when_hidden(&self) -> bool {
        !self.tabs.is_empty()
            || self.editors.values().any(|document| document.is_dirty())
            || self.pending_open.is_some()
            || self.loading
            || self.writing
            || self.debug.loading
            || self.debug.session.is_some()
            || self.testing.running
            || self.testing.discovering
            || self.profiler.busy
            || self.profiler.counters_running
            || self.profiler.counter_read_pending
            || self.profiler.work.is_some()
            || self.scm.busy
            || self.scm.baseline_busy
            || self.scm.history_busy
    }

    /// Expands a folder that is closed, or closes one that is open.
    pub fn toggle_folder(&mut self, path: &str) {
        if !self.open_folders.remove(path) {
            self.open_folders.insert(path.to_string());
        }
    }

    /// Sets the text used to filter project tree paths.
    pub fn set_file_filter(&mut self, filter: String) {
        self.file_filter = filter;
    }

    /// Makes a row the selection.
    pub fn select(&mut self, path: &str) {
        self.selected = Some(path.to_string());
        self.editor_focus = false;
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
        self.open_tab_at(path, line, None)
    }

    /// Opens or activates a file tab at an optional one-based line and column.
    pub fn open_tab_at(
        &mut self,
        path: &str,
        line: Option<usize>,
        column: Option<usize>,
    ) -> (usize, bool) {
        if let Some(index) = self.tabs.iter().position(|tab| tab.path == path) {
            if let Some(tab) = self.tabs.get_mut(index) {
                if line.is_some() {
                    tab.line = line;
                    tab.column = column;
                }
            }
            self.active = Some(index);
            self.reveal_in_tree(path);
            self.editor_focus = true;
            return (index, false);
        }
        self.tabs.push(OpenTab {
            path: path.to_string(),
            body: TabBody::Loading,
            line,
            column,
        });
        let index = self.tabs.len() - 1;
        self.active = Some(index);
        self.reveal_in_tree(path);
        self.editor_focus = true;
        (index, true)
    }

    /// Stores what a tab shows once its file was read. Does nothing when the tab was closed meanwhile.
    pub fn set_tab_body(&mut self, path: &str, body: TabBody) {
        if let Some(tab) = self.tabs.iter_mut().find(|tab| tab.path == path) {
            tab.body = body;
        }
    }

    /// Selects a file's row and unfolds the folders above it.
    pub fn reveal_in_tree(&mut self, path: &str) {
        for (at, _) in path.match_indices('/') {
            self.open_folders.insert(path[..at].to_string());
        }
        self.selected = Some(path.to_string());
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

pub(crate) fn same_folder(left: Option<&str>, right: Option<&str>) -> bool {
    match (left, right) {
        (None, None) => true,
        (Some(left), Some(right)) => {
            let left = folder_key(left);
            let right = folder_key(right);
            if cfg!(windows) {
                left.to_lowercase() == right.to_lowercase()
            } else {
                left == right
            }
        }
        _ => false,
    }
}

fn hidden_key(
    folders: &std::collections::HashMap<String, Box<FilesState>>,
    folder: &str,
) -> Option<String> {
    folders
        .keys()
        .find(|key| same_folder(Some(key), Some(folder)))
        .cloned()
}

fn folder_key(folder: &str) -> String {
    let mut normalized = if cfg!(windows) {
        folder.replace('/', "\\")
    } else {
        folder.to_string()
    };
    let is_drive_root = normalized.chars().count() == 3
        && normalized.chars().nth(1) == Some(':')
        && normalized.ends_with('\\');
    if !is_drive_root {
        while normalized.ends_with('\\') || normalized.len() > 1 && normalized.ends_with('/') {
            normalized.pop();
        }
    }
    normalized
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
        let moved: Vec<(String, String)> = self
            .editors
            .keys()
            .filter(|path| is_within(path, from))
            .map(|path| {
                let rest = path.get(from.len()..).unwrap_or_default();
                (path.clone(), format!("{to}{rest}"))
            })
            .collect();
        for (old, new) in moved {
            if let Some(mut document) = self.editors.remove(&old) {
                document.path = new.clone();
                document.saving = false;
                self.editors.insert(new, document);
            }
        }
        if let Some(preview) = &mut self.preview_tab {
            if is_within(preview, from) {
                let rest = preview.get(from.len()..).unwrap_or_default();
                *preview = format!("{to}{rest}");
            }
        }
        for tab in &mut self.tabs {
            if is_within(&tab.path, from) {
                let rest = tab.path.get(from.len()..).unwrap_or_default();
                tab.path = format!("{to}{rest}");
            }
        }
    }

    /// Closes the tabs of a file, or of every file inside a folder, that was deleted.
    pub fn forget_path(&mut self, path: &str) {
        self.editors.retain(|open, _| !is_within(open, path));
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
        Option<String>,
        Vec<dawsha_debug::model::ToolchainStatus>,
    ),
    String,
>;

/// The explorer's menu for one row, where it was asked for.
#[derive(Debug, Clone, PartialEq)]
pub struct RowMenu {
    /// The row's project path.
    pub path: String,
    /// Whether the row is a folder.
    pub folder: bool,
    /// Where the pointer was in the window.
    pub at: iced::Point,
}

/// Which picker at the top of the explorer is open.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum LocationMenu {
    /// Projects and worktrees.
    Project,
    /// Branches.
    Branch,
}

/// A message of the Files layout.
#[derive(Debug, Clone)]
pub enum FilesMsg {
    /// A path from a terminal was handed to another program.
    PathRan(Result<(), String>),
    /// A tab that could not be read: whether the file was deleted against main.
    DeletedRead(String, bool),
    /// The finder, tabs, tree marks and side editor.
    Shell(crate::files_shell::ShellMsg),
    /// The preview of a Markdown, picture or diagram tab.
    Preview(crate::app::files::preview::PreviewMsg),
    /// Opens or closes the Changes section.
    ToggleChangesSection,
    /// Opens or closes the Open in sessions section.
    ToggleOpenSessionsSection,
    /// Refreshes open-session file records.
    OpenSessionsRefresh,
    /// Open-session file records finished loading for a folder and request.
    OpenSessionsLoaded(u64, String, Result<Vec<OpenSessionFile>, String>),
    /// Performs an OS file action for a project file or folder.
    FileAction(crate::file_actions::FileAction, Option<String>),
    /// A Files action finished resolving and launching its target.
    FileActionFinished(u64, String, Result<(), String>),
    /// Reads the active file's local and Git history.
    HistoryRefresh,
    /// The history list finished loading.
    HistoryListed(
        HistoryRequest,
        Result<Vec<dawsha_files::HistoryVersion>, String>,
    ),
    /// The saved versions were listed but the Git commits could not be read.
    HistoryCommitsFailed(HistoryRequest, Vec<dawsha_files::HistoryVersion>, String),
    /// Selects and reads a saved version.
    HistorySelect(String),
    /// A saved version's text finished loading.
    HistoryRead(HistoryRequest, Result<String, String>),
    /// Builds a comparison with the current editor buffer.
    HistoryCompare,
    /// Loads another timeline entry as the comparison target.
    HistoryCompareWith(String),
    /// The requested comparison target was read.
    HistoryCompared(HistoryRequest, Result<String, String>),
    /// Asks to restore a named version.
    HistoryAskRestore(String),
    /// Confirms or cancels the pending restore.
    HistoryConfirmRestore(bool),
    /// The current buffer was safely stored before a restore attempt.
    HistoryRestoreSnapshot(HistoryRequest, String, String, Result<(), String>),
    /// Refreshes project config files.
    ConfigRefresh,
    /// Config files finished loading.
    ConfigLoaded(Result<Vec<crate::file_config::ConfigFile>, String>),
    /// Reveals a masked value after re-reading its source.
    ConfigReveal(String, String, usize),
    /// A masked value finished revealing.
    ConfigRevealed(String, usize, Result<String, String>),
    /// Refreshes project checkouts.
    WorkspacesRefresh,
    /// Git worktrees finished loading.
    WorkspacesLoaded(Result<(bool, Vec<CheckoutEntry>), String>),
    /// Which checkouts have changes not committed.
    WorkspacesChanged(Vec<String>),
    /// Switches the Files view to a listed checkout.
    WorkspaceSelect(String),
    /// A requested checkout was revalidated against Git.
    WorkspaceSelected(Result<String, String>),
    /// Selects a Config environment; empty means base files only.
    ConfigEnvironment(String),
    /// Updates the Config key filter.
    ConfigFilter(String),
    /// Updates the timeline search field.
    TimelineQuery(String),
    /// Changes the timeline event filter.
    TimelineFilter(dawsha_timeline::TimelineFilter),
    /// Selects which agent's logs to search.
    TimelineAgent(Option<dawsha_agents::scan::Agent>),
    /// Chooses whether timeline search includes all projects or only the current folder.
    TimelineProject(bool),
    /// Starts a saved timeline search.
    TimelineSearch,
    /// A timeline search completed.
    TimelineSearched(
        u64,
        Result<crate::timeline_tools::TimelineSearchReport, String>,
    ),
    /// Export timeline search results.
    TimelineExport,
    /// Export a matching session transcript.
    TranscriptExport(String),
    /// An export completed.
    TimelineExported(Result<String, String>),
    /// Reopens the active file using a selected encoding.
    ReopenEncoding(String),
    /// Make the next save write the open file in this encoding.
    SaveEncoding(String),
    /// Reopening the file with a selected encoding finished.
    EditorEncodingOpened(EncodingReadRequest, Result<EditorDocument, String>),
    /// A Files worker completed for the folder where it started.
    FolderDone(String, Box<FilesMsg>),
    /// Refresh source control status.
    ScmRefresh,
    /// A source control worker completed.
    ScmDone(Result<ScmResult, String>),
    /// A source control worker completed for a particular project folder.
    ScmFolderDone(String, Box<FilesMsg>),
    /// Select a changed path and load its diff.
    ScmSelect(String),
    /// Change the commit message.
    ScmMessage(String),
    /// Toggle the diff layout.
    ScmLayout,
    /// Stage or ask to revert one hunk from the selected file.
    ScmHunkAction(String, usize, bool),
    /// Confirm or cancel a hunk revert.
    ScmHunkConfirm(bool),
    /// Run a source control action.
    ScmAction(ScmAction),
    /// Confirm or cancel a pending discard.
    ScmDiscardConfirm(bool),
    /// Build a replace-in-files preview.
    ScmReplacePreview,
    /// The replacement preview completed.
    ScmReplacePreviewDone(Result<dawsha_files::ReplacePreview, String>),
    /// Change replacement text.
    ScmReplacement(String),
    /// Apply the current replacement preview.
    ScmReplaceAll,
    /// Applying a replacement preview finished.
    ScmReplaceDone(Result<usize, String>),
    /// Open a conflict merge view.
    ScmOpenConflict(String),
    /// Choose a side for one conflict.
    ScmResolveConflict(usize, dawsha_files::Resolution),
    /// Save all resolved conflict choices.
    ScmSaveConflict,
    /// Close the conflict merge without saving.
    ScmCancelConflict,
    /// A conflict merge was loaded or saved.
    ScmConflictDone(Result<ScmConflict, String>),
    /// Saving the resolved merge finished.
    ScmConflictSaved(Result<String, String>),
    /// Run Fetch, Stash, Apply last stash, or switch/create a branch.
    ScmQuick(ScmQuickAction),
    /// Load local and remote branch names.
    ScmBranches,
    /// A fresh dirty report for a branch switch completed.
    ScmSwitchCheckDone(
        ScmBranch,
        Result<crate::app::files::git_extras::DirtyReport, String>,
    ),
    /// The branch list worker completed.
    ScmBranchesDone(Result<Vec<ScmBranch>, String>),
    /// Change the branch name field.
    ScmBranchName(String),
    /// Confirm or cancel stashing before a branch switch.
    ScmSwitchConfirm(bool),
    /// Include or leave untracked files in a branch-switch stash.
    ScmSwitchUntracked(bool),
    /// Refresh the bounded dirty report.
    ScmDirtyReport,
    /// The dirty report worker completed.
    ScmDirtyReportDone(Result<crate::app::files::git_extras::DirtyReport, String>),
    /// Refresh untracked folder rows.
    ScmUntrackedFolders,
    /// The untracked folder worker completed.
    ScmUntrackedFoldersDone(Result<Vec<crate::app::files::git_extras::UntrackedFolder>, String>),
    /// Add one untracked folder to .gitignore.
    ScmIgnoreFolder(String),
    /// The ignore update finished.
    ScmIgnoreDone(Result<(String, bool), String>),
    /// Load the selected file's commit history.
    ScmHistoryLoad(String),
    /// File history completed, tagged with its requested path.
    ScmHistoryDone(
        String,
        Result<Vec<crate::app::files::history::FileCommit>, String>,
    ),
    /// Load one commit's details and file snapshot.
    ScmCommitLoad(String, String),
    /// Commit details completed, tagged with their path and commit.
    ScmCommitDone(
        String,
        String,
        Result<crate::app::files::history::FileCommitDetails, String>,
    ),
    /// Record a repository baseline for this session.
    ScmBaseline,
    /// Baseline worker completed.
    ScmBaselineDone(Result<dawsha_git::SessionBaseline, String>),
    /// Changed files were loaded against a session baseline.
    ScmBaselineStatusDone(
        dawsha_git::SessionBaseline,
        Result<dawsha_git::RepoStatus, String>,
    ),
    /// Select one file changed since the baseline.
    ScmSinceSelect(String),
    /// Session diff worker completed, tagged with its path.
    ScmSinceDone(String, Result<ScmDiff, String>),
    /// Load an image snapshot from the merge base.
    ImageBaseLoad(String),
    /// Image snapshot result tagged with its requested path.
    ImageBaseDone(String, Result<Vec<u8>, String>),
    /// The listing of a folder came back; it is dropped when the folder is no longer the one shown.
    Listed(String, Result<ExplorerListing, String>),
    /// Reads the listing again.
    Refresh,
    ToggleFolder(String),
    /// Closes every expanded folder in the project tree.
    CollapseFolders,
    /// Filters the project tree by a path fragment.
    FilterFiles(String),
    /// Opens the project tree and focuses its file filter.
    FocusFileFilter,
    /// Search the Go to file picker.
    GoToQuery(String),
    /// Open a project-relative file selected in the picker.
    GoToChoose(String),
    /// Close the Go to file picker.
    GoToClose,
    Select(String),
    /// Opens a file in a tab (from the tree or a search hit, at a line).
    Open(String, Option<usize>),
    /// Opens a verified file link in a tab at its line and column.
    OpenAt(String, Option<usize>, Option<usize>),
    ToggleIgnored,
    /// Expands or collapses the project tree section.
    ToggleProjectSection,
    SetMode(FilesMode),
    /// Selects and opens a bottom panel tab.
    BottomPanelSelect(FilesBottomPanel),
    /// Expands or collapses the bottom panel body.
    BottomPanelToggle,
    /// Starts dragging the bottom panel separator.
    BottomPanelResizeStart,
    /// Ends dragging the bottom panel separator and saves its height.
    BottomPanelResizeEnd,
    /// Ends any Files resize when the left mouse button is released in the window.
    DragEnd,
    /// Starts dragging a column separator.
    ColumnResizeStart(FilesSplitter),
    /// Ends dragging a column separator and saves its widths.
    ColumnResizeEnd,
    /// Selects an inspector tab.
    InspectorSelect(FilesInspectorTab),
    /// Reads symbols for the active file from the existing language service.
    OutlineRefresh,
    /// The outline query finished for a specific active path and request number.
    OutlineLoaded(String, u64, Result<Vec<OutlineSymbol>, String>),
    /// Opens an outline symbol at its source line.
    OutlineOpen(String, usize),
    /// Shows or hides the right inspector.
    InspectorToggle,
    /// Opens or closes the active file's encoding choices.
    EncodingMenuToggle,
    ActivateTab(usize),
    CloseTab(usize),
    /// The pointer is over this open file's tab.
    TabHover(Option<usize>),
    /// The left button went down somewhere in Files.
    TabPress,
    /// The file of a tab was read.
    Viewed(String, Result<ViewFile, String>),
    /// An editable text file finished loading.
    EditorLoaded(String, Result<EditorDocument, String>),
    /// Saves the active editor tab.
    SaveActive,
    /// Inserts text read from the system clipboard into the active tab.
    EditorPaste(String),
    /// Updates the active editor's find query.
    FindQuery(String),
    /// Updates the active editor's replacement text.
    FindReplacement(String),
    /// Moves to the next matching editor range.
    FindNext,
    /// Replaces the current editor match.
    FindReplace,
    /// Replaces every editor match.
    FindReplaceAll,
    /// Closes the editor find strip.
    FindClose,
    /// The editor's pointer, menus, find switches and marks.
    Editor(crate::app::files::editor_actions::EditorMsg),
    /// Opens the menu of an explorer row; true for a folder.
    RowMenu(String, bool),
    /// Closes the explorer's menus.
    MenusClose,
    /// Closes the menus and does what the picked entry says.
    MenuPick(Box<FilesMsg>),
    /// Copies a row's path: false for the full path, true for the project path.
    CopyPath(String, bool),
    /// Shows what changed in a file.
    ShowChanges(String),
    /// Opens a file in a tab that stays.
    OpenPinned(String),
    /// Opens a file in the preview tab.
    OpenPreview(String),
    /// Opens or closes a picker at the top of the explorer.
    LocationToggle(LocationMenu),
    /// Shows another project or worktree folder.
    ChooseFolder(String),
    /// The requested editor save finished.
    EditorSaved(String, String, Vec<u8>, Result<Saved, SaveFailure>),
    /// The open files were read again, for the project folder named.
    DiskRead(String, Vec<DiskSeen>),
    /// Asks what to do about the named file's change on disk.
    DiskReview(String),
    /// Answers the change on disk dialog.
    DiskChoice(DiskChoice),
    /// Chooses an action in the unsaved tab close confirmation.
    CloseChoice(CloseChoice),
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
    /// The selected configuration was persisted for its project.
    DebugSelected(String, Result<(), String>),
    /// Opens or closes the run configuration picker.
    DebugPickerToggle,
    /// The text of the picker's search box.
    DebugPickerQuery(String),
    /// Picks the first configuration the search shows.
    DebugPickerSubmit,
    /// Opens the Run panel with a blank configuration form.
    DebugPickerAdd,
    /// The project's configurations were detected again.
    DebugDetected(String, Result<DebugFound, String>),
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
    /// The breakpoint menu, its details and removing all.
    Breakpoint(crate::app::files::breakpoints::BreakpointMsg),
    /// Stops one running app.
    DebugStopApp(String),
    /// Restarts one running app.
    DebugRestartApp(String),
    /// Shows one app's output.
    DebugShowOutput(String),
    /// Opens or closes the list of running apps.
    DebugRunningToggle,
    /// Puts off restarting an app to apply saved changes.
    DebugRestartLater(String),
    /// Opens a running app's address.
    DebugOpenUrl(String),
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
    /// Starts the selected configuration in Hot Reload mode when it supports it.
    DebugHot,
    /// Retry the selected run on the next port.
    DebugNextPort,
    /// Ask before stopping the listener that owns the failed run's port.
    DebugStopPortOwner,
    /// Confirm or cancel stopping the named port owner.
    DebugConfirmStopOwner(bool),
    /// The confirmed port owner stop finished.
    DebugPortOwnerStopped(Result<bool, String>),
    /// Stops the latest app started from the panel.
    DebugStop,
    /// Opens the confirmation before stopping every project app.
    DebugAskStopAll,
    /// Confirms or cancels stopping every project app.
    DebugConfirmStopAll(bool),
    /// Stopping every run app finished.
    DebugStopAllDone(String, Result<(), String>),
    /// Restarts the latest app started from the panel.
    DebugRestart,
    /// A run or restart returned from the service.
    DebugOutcome(Result<dawsha_debug::model::RunOutcome, String>),
    /// A source file was saved in the current project.
    DebugFileSaved(String, String),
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
    NavigationState(Option<String>, bool),
    /// Restarts the server for a project file.
    NavigationRestart(String, String),
    /// A server restart completed for one project file.
    NavigationRestarted(u64, String, String, Result<(), String>),
    /// Installs csharp-ls for a project with an available dotnet SDK.
    NavigationInstall(String),
    /// The C# language server installation finished for one project.
    NavigationInstalled(u64, String, Result<(), String>),
    /// Reads whether the project has a TypeScript server and whether it was approved.
    NavigationWorkspaceTypescriptRead(String),
    /// The TypeScript server status for one project arrived.
    NavigationWorkspaceTypescriptLoaded(String, Result<Option<WorkspaceTypescriptStatus>, String>),
    /// Opens or closes the project TypeScript approval confirmation.
    NavigationWorkspaceTypescriptPrompt(bool),
    /// Approves or revokes the project's TypeScript server.
    NavigationWorkspaceTypescriptChoose(String, bool),
    /// The approval choice finished for one project.
    NavigationWorkspaceTypescriptChanged(
        u64,
        String,
        Result<(Option<WorkspaceTypescriptStatus>, Option<String>), String>,
    ),
    /// Run code navigation at the active editor caret.
    NavigationGo(dawsha_lsp::nav_client::NavQuery),
    /// Add the active selection or symbol and its references to an agent prompt.
    AskAgent,
    /// The code context was collected for this request and folder.
    AskAgentDone(u64, String, String, Result<String, String>),
    /// Ask an agent about the open profiler trace or heap comparison.
    ProfilerAsk,
    /// A code navigation query completed for its originating file.
    NavigationGoLoaded(
        u64,
        String,
        String,
        Result<
            (
                Option<crate::app::files::nav::Hit>,
                crate::app::files::nav::NavPanel,
            ),
            String,
        >,
    ),
    /// Cancels the active code navigation query.
    NavigationCancel,
    /// Scans changed project symbols for callers that were not updated.
    StaleCallersRun,
    /// Search the current stale callers report.
    StaleCallersSearch(String),
    /// A stale callers scan completed for its originating project.
    StaleCallersLoaded(
        u64,
        String,
        Result<dawsha_lsp::stale_callers::StaleReport, String>,
    ),
    /// Dismisses or invalidates the active stale callers scan.
    StaleCallersCancel,
    /// Opens one stale caller in the Files editor.
    StaleCallersOpen(String, u64),
    /// Show callers or callees for the active symbol.
    NavigationCalls(dawsha_lsp::nav_extras::CallDirection),
    /// Show hover documentation at the caret.
    NavigationHover,
    /// Show hover documentation at the pointer's editor offset.
    NavigationHoverAt(String, usize),
    /// Open one code navigation result.
    NavigationOpen(String, usize),
    /// Moves to the previous code navigation location.
    NavigationBack,
    /// Moves to the next code navigation location.
    NavigationForward,
    /// Opens or closes the path bar's more menu.
    PathMenuToggle,
    /// Close the current navigation panel or hover card.
    NavigationDismiss,
    /// Start renaming the symbol under the caret.
    NavigationRenameStart,
    /// Change the proposed symbol name.
    NavigationRenameName(String),
    /// Build a language-server rename preview.
    NavigationRenamePreview,
    /// Apply the current rename preview.
    NavigationRenameApply,
    /// Close rename without applying edits.
    NavigationRenameCancel,
    /// Discover tests in the current project.
    TestingDiscover,
    /// Run every discovered test.
    TestingRunAll,
    /// Run one discovered test.
    TestingRunOne(String),
    /// Run the tests that failed most recently.
    TestingRunFailed,
    /// Stop the active test run.
    TestingCancel,
    /// Include coverage in the next run.
    TestingCoverage(bool),
    /// The tests filter changed.
    TestingFilter(String),
    /// A row of the tests tree was pressed.
    TestingRow(String),
    /// Runs the tests under a row.
    TestingRunMany(Vec<String>),
    /// Debugs one test.
    TestingDebug(String),
    /// Turns rerunning on save on or off.
    TestingRerunOnSave(bool),
    /// A file was saved; its tests may be due a rerun.
    TestingSaved(String),
    /// The wait after a save ended.
    TestingRerunDue(u64),
    /// A test discovery completed.
    TestingDiscovered(Result<dawsha_testing::model::Discovery, String>),
    /// A queued test result arrived.
    TestingEvent(dawsha_testing::model::TestEvent),
    /// Coverage lines from the latest run.
    TestingCoverageLoaded(Vec<dawsha_testing::model::TestCoverageLine>),
    /// Check profiler status, process list, traces and heaps.
    ProfilerRefresh,
    /// A profiler read completed.
    ProfilerLoaded(
        Result<dawsha_profiler::model::ProfilerStatus, String>,
        Result<Vec<dawsha_profiler::model::ProfilerProcess>, String>,
        Vec<dawsha_profiler::model::TraceInfo>,
        Vec<dawsha_profiler::model::HeapInfo>,
    ),
    /// Install one diagnostics tool.
    ProfilerInstall(dawsha_profiler::model::ProfilerToolName),
    /// Select a running .NET process.
    ProfilerSelect(u32),
    /// A profiler tool installation completed.
    ProfilerInstalled(Result<(), String>),
    /// Start live counters for the selected process.
    ProfilerCountersStart,
    /// Live counter start completed.
    ProfilerCountersStarted(Result<(), String>),
    /// A live counter read completed.
    ProfilerCountersRead(dawsha_profiler::model::CounterRead),
    /// Stop live counters.
    ProfilerCountersStop,
    /// Start recording a trace.
    ProfilerRecordStart,
    /// Stop and open the current trace.
    ProfilerRecordStop,
    /// Cancel and discard the current recording.
    ProfilerRecordCancel,
    /// Open a saved trace.
    ProfilerOpenTrace(String),
    /// A trace was opened.
    ProfilerTraceOpened(Result<dawsha_profiler::model::OpenTrace, String>),
    /// Dims the flame graph's frames that do not hold these words.
    ProfilerSearch(String),
    /// Picks a frame of the flame graph.
    ProfilerPickNode(usize),
    /// Zooms the flame graph to a frame.
    ProfilerZoom(usize),
    /// Escape on the profiler document: the zoom first, then the document.
    ProfilerEscape,
    /// Shows the profiler frame and inclusive time under the pointer.
    ProfilerFrameHovered(Option<(String, f64)>),
    /// Opens a profiler frame's project source when it resolves inside the project.
    ProfilerFrameSelected(String),
    /// Take a heap snapshot.
    ProfilerHeapTake,
    /// Compare two heap snapshots.
    ProfilerHeapDiff(String, String),
    /// A heap diff completed.
    ProfilerHeapDiffLoaded(
        String,
        String,
        Result<dawsha_profiler::gcdump::HeapDiff, String>,
    ),
    /// Opens the profiler's document on a view, or closes it.
    ProfilerStage(Option<ProfilerTab>),
    /// Opens or closes the process list.
    ProfilerTargetToggle,
    /// Opens a saved trace in the document.
    ProfilerPickTrace(String),
    /// Opens the heap view on a snapshot and the one before it.
    ProfilerPickHeap(String),
    /// Pauses or resumes the live counters.
    ProfilerPause,
    /// Sorts the hot spots.
    ProfilerSort(HotSort),
    /// Answers the profiler's question.
    ProfilerConfirm(bool),
    /// A recording started, or did not.
    ProfilerRecordStarted(Result<(), String>),
    /// A heap snapshot was taken, or was not.
    ProfilerHeapTaken(Result<(), String>),
    /// Export the open trace or its hot paths through a save dialog.
    ProfilerExport(String, bool),
    /// A profiler operation completed.
    ProfilerOperationDone(Result<(), String>),
    /// The Source control screen.
    Scm(ScmUi),
    /// The Dependencies and Pull request tabs.
    ToolTab(ToolTabMsg),
}

/// The project-local TypeScript server candidate and its approval state.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct WorkspaceTypescriptStatus {
    /// Absolute path to the project-owned TypeScript server.
    pub path: String,
    /// Whether the user approved this exact server version.
    pub approved: bool,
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

/// Result returned by a source control worker.
#[derive(Debug, Clone)]
pub struct ScmResult {
    /// Repository status after the operation.
    pub status: dawsha_git::RepoStatus,
    /// Diff for the selected file, when requested.
    pub diff: Option<ScmDiff>,
    /// Feedback after a successful write.
    pub notice: Option<String>,
}

/// The two texts shown in a changed file's diff.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ScmDiff {
    /// The committed version, or empty for a new file.
    pub base: String,
    /// The current working tree version.
    pub current: String,
    /// Hunks that can be staged or reverted.
    pub hunks: Vec<ScmHunk>,
}

/// One bounded text hunk from a Git diff.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ScmHunk {
    /// Old start and count, then new start and count.
    pub coordinates: [usize; 4],
    /// Header and body sent to `git apply`.
    pub patch: String,
}

/// A Git conflict's three-way merge and the user's per-conflict choices.
#[derive(Debug, Clone)]
pub struct ScmConflict {
    /// Project relative path being resolved.
    pub path: String,
    /// Base, current, and incoming chunks.
    pub merge: dawsha_files::MergeResult,
    /// Resolution choices in conflict order.
    pub resolutions: Vec<Option<dawsha_files::Resolution>>,
    /// Where the merged text goes.
    pub target: ConflictTarget,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub enum ConflictTarget {
    /// The working file of a Git conflict, as it was when the merge opened.
    Working(Option<DiskStamp>),
    /// The open editor, over these disk bytes; nothing is written.
    Editor(Vec<u8>),
}

/// A source control operation.
#[derive(Debug, Clone)]
pub enum ScmAction {
    /// Stage a path.
    Stage(String),
    /// Unstage a path.
    Unstage(String),
    /// Stage every working tree change.
    StageAll,
    /// Unstage every staged change.
    UnstageAll,
    /// Discard a path's working tree changes.
    Discard(String),
    /// Put several ticked files back, deleting the new ones.
    DiscardMany(Vec<String>),
    /// Commit staged changes.
    Commit,
    /// Push the current branch to its configured upstream.
    Push,
    /// Pull from the configured upstream using a fast-forward only merge.
    Pull,
}

/// A Git operation exposed by the Files source control panel.
#[derive(Debug, Clone)]
pub enum ScmQuickAction {
    /// Fetch remote refs and prune deleted ones.
    Fetch,
    /// Stash tracked and untracked changes.
    Stash,
    /// Apply and remove the latest stash.
    StashPop,
    /// Switch to a local branch.
    Switch(ScmBranch),
    /// Stash all local changes, then switch to a local branch.
    StashAndSwitch(ScmBranch, bool),
    /// Create and switch to a branch.
    Create(String),
}

/// The user's choice when closing a tab with unsaved changes.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum CloseChoice {
    /// Save the file, then close its tab.
    Save,
    /// Discard edits and close the tab.
    Discard,
    /// Keep the tab open.
    Cancel,
}
