//! Defines HTTP workspace state, messages and their shared identifiers.

use iced::widget::text_editor;
use serde_json::Value;
use std::collections::HashMap;
use std::sync::atomic::AtomicBool;
use std::sync::{Arc, Mutex};

pub(super) static MACHINE_STATE_LOCK: Mutex<()> = Mutex::new(());
pub(super) static TAB_PERSIST_VERSIONS: Mutex<std::collections::BTreeMap<std::path::PathBuf, u64>> =
    Mutex::new(std::collections::BTreeMap::new());

/// State shown by the HTTP workspace.
#[derive(Default)]
pub struct HttpState {
    /// The active HTTP workspace section.
    pub page: HttpPage,
    /// Collection request search text.
    pub search: String,
    /// Completed requests kept in this window for the History view.
    pub history: Vec<Value>,
    /// Search text for visible history entries.
    pub history_search: String,
    /// The id of the call picked on the History page.
    pub history_selected: Option<String>,
    /// The console, past calls and long bodies.
    pub results: super::results::Results,
    /// Whether the short GraphQL editor shows the variables instead of the query.
    pub graphql_variables_shown: bool,
    /// Request row whose action menu is open.
    pub request_menu: Option<String>,
    /// Dawsha 1 compatible workspace data.
    pub workspace: Option<Value>,
    /// Machine-local cookie jar rows loaded for the active project.
    pub cookies: Vec<Value>,
    /// The WebSocket of each request tab, by tab id.
    pub sockets: HashMap<String, super::http_websocket::Socket>,
    /// Whether the clear-all cookie confirmation is visible.
    pub confirm_clear_cookies: bool,
    /// Workspace loading has started.
    pub loading: bool,
    /// The cURL command being typed in the import dialog.
    pub curl_prompt: Option<String>,
    /// A finished action worth saying in the status bar.
    pub notice: Option<String>,
    /// Workspace load or save error.
    pub error: Option<String>,
    /// Selected collection id.
    pub collection_id: Option<String>,
    /// Collections whose request trees are visible in the side pane.
    pub expanded_collections: Vec<String>,
    /// Selected request id.
    pub request_id: Option<String>,
    /// Whether the editor currently holds a request that has not been saved.
    pub request_is_new: bool,
    /// Stable key for the active request tab, including unsaved drafts.
    pub request_tab_id: Option<String>,
    /// Open saved request tabs in the active collection.
    pub open_requests: Vec<String>,
    /// Request editor state kept separately for every open request tab.
    pub request_tabs: HashMap<String, RequestTabState>,
    /// Whether the currently selected request differs from its saved version.
    pub request_is_dirty: bool,
    /// Pending confirmation to discard request edits while closing or leaving.
    pub discard_confirmation: Option<HttpDiscardAction>,
    /// Editable request name shown in the request header.
    pub request_name: String,
    /// Editable request URL shown in the request line.
    pub request_url: String,
    /// Whether query parameters are being edited in the plain bulk format.
    pub params_bulk_edit: bool,
    /// The key/value row that currently exposes its delete action.
    pub hovered_key_value: Option<String>,
    /// Editable HTTP method shown in the request line.
    pub request_method: String,
    /// Request type for the selected request.
    pub request_kind: String,
    /// The drop-down menu that is open.
    pub menu: Option<HttpMenu>,
    /// Whether the HTTP console is open.
    pub console_open: bool,
    /// Whether the generated request code drawer is visible.
    pub code_open: bool,
    /// Language shown in the request code drawer.
    pub code_language: String,
    /// Names of the variables defined in the active scopes, for colouring `{{name}}`.
    pub known_variables: Vec<String>,
    /// The response body shaped for drawing, kept so no frame parses it again.
    pub response_view: crate::app::http_view_data::ResponseView,
    /// Request and response arrangement.
    pub layout: HttpLayout,
    /// Independent resizable pane states for side-by-side and stacked layouts.
    pub split_grids: HttpSplitGrids,
    /// Active request editor section.
    pub request_tab: RequestSection,
    /// History status filter: empty for any, a first digit, or `failed`.
    pub history_status: String,
    /// History method filter; empty for any.
    pub history_method: String,
    /// History sender filter; empty for anyone.
    pub history_who: String,
    /// Open tab of the past call.
    pub history_tab: usize,
    /// The quick request line of the Side panel.
    pub quick: super::quick::Quick,
    /// The project of the session the Side panel shows.
    pub side: super::session::SideProject,
    /// An agent's request waiting for its project to load before it opens.
    pub edit_after_load: Option<dawsha_http::agent::Approval>,
    /// A past call waiting for its project to load before it opens.
    pub call_after_load: Option<(Option<String>, String)>,
    /// The clear-history question is open.
    pub confirm_clear_history: bool,
    /// Folder or collection name being typed.
    pub naming: Option<crate::app::http::folders::Naming>,
    /// Folder waiting for the delete answer.
    pub delete_folder: Option<crate::app::http::folders::FolderDelete>,
    /// Environment open on the Environments page; `None` is the globals.
    pub env_edit: Option<String>,
    /// Secret values are shown on the Environments page.
    pub env_reveal: bool,
    /// Typed variables are waiting to be written.
    pub env_dirty: bool,
    /// Counts variable edits, so only the last one writes.
    pub env_seq: u64,
    /// Variable row and name waiting for the delete answer.
    pub delete_variable: Option<(usize, String)>,
    /// Cookie name, domain and path waiting for the delete answer.
    pub delete_cookie: Option<(String, String, String)>,
    /// The workspace as it was before a delete, put back if the save fails.
    pub delete_undo: Option<Box<Value>>,
    /// The long table cell that is showing its input.
    pub editing_cell: Option<String>,
    /// JSON editor for the active request section.
    pub section_editor: crate::app::http::Held,
    /// The bulk rows of the Params section, typed as lines.
    pub bulk_editor: text_editor::Content,
    /// Multiline raw request body editor.
    pub body_editor: crate::app::http::code::CodeField,
    /// Multiline GraphQL query editor.
    pub graphql_editor: crate::app::http::code::CodeField,
    /// Multiline GraphQL variables editor.
    pub graphql_variables_editor: crate::app::http::code::CodeField,
    /// Enabled request headers shown on the Headers tab.
    pub header_count: usize,
    /// Active response detail section.
    pub response_tab: ResponseSection,
    /// The variable matrix, shown instead of the environment editor.
    pub matrix: Option<super::matrix::MatrixState>,
    /// The "All projects" tree, shown instead of this project's.
    pub all_projects: Option<super::projects::AllProjects>,
    /// A request of another project, opened once that project is loaded.
    pub open_after_load: Option<(Option<String>, String, String)>,
    /// Names used in the address, the sent headers and the body of the open request.
    pub request_variables: Vec<String>,
    /// The variable whose card is open.
    pub variable_card: Option<String>,
    /// Focus, find and hover of the body and script editors.
    pub code: crate::app::http::code::CodeState,
    /// The value being typed in that card.
    pub variable_text: Option<String>,
    /// The row being dragged in the tree: collection and item.
    pub drag: Option<(String, String)>,
    /// The save dialog of a request without a collection.
    pub save_as: Option<super::tree_ops::SaveAs>,
    /// The session HTTP was opened from.
    pub return_to: Option<super::tree_ops::ReturnTo>,
    /// Search, folding, the tests filter and the failure hint.
    pub tools: super::response_tools::ResponseTools,
    /// Pinned baselines and the comparison with the shown response.
    pub diff: super::diff::DiffState,
    /// Whether response JSON is shown raw.
    pub response_raw: bool,
    /// Whether an HTML response is shown as a page.
    pub response_preview: bool,
    /// JSON editor for the selected request, including all supported auth and body kinds.
    pub editor: crate::app::http::Held,
    /// JavaScript editor for the selected request's active script phase.
    pub script_editor: crate::app::http::code::CodeField,
    /// Whether the active script editor shows the pre-request or post-response phase.
    pub script_phase: bool,
    /// Last request result.
    pub response: Option<Value>,
    /// Request is currently running.
    pub sending: bool,
    /// Cancels the active request.
    pub send_cancel: Option<Arc<AtomicBool>>,
    /// Number of the latest send; an older answer is dropped.
    pub send_seq: u64,
    /// Whether the code drawer shows and copies real secrets.
    pub include_secrets: bool,
    /// The code drawer's text, rebuilt after each action.
    pub code_text: String,
    /// Request editor value captured when the current send began.
    pub sent_request: Option<Value>,
    /// Request id associated with the current send.
    pub sent_request_id: Option<String>,
    /// Open tab key associated with the current send.
    pub sent_tab_id: Option<String>,
    /// Collection id associated with the current send.
    pub sent_collection_id: Option<String>,
    /// Secret values captured for masking the current history entry.
    pub sent_secrets: Vec<String>,
    /// Sends left running when the project changed, to be kept where they were made.
    pub detached_sends: std::collections::HashSet<u64>,
    /// Collection the runner is on; the selected one when absent.
    pub runner_collection: Option<String>,
    /// Folder the runner is limited to.
    pub runner_folder: Option<String>,
    /// Run responses are not kept in History.
    pub runner_skip_responses: bool,
    /// Variables a run changes are written to the workspace.
    pub runner_keep_variables: bool,
    /// Collection runner is currently running.
    pub running: bool,
    /// Cancels the collection runner.
    pub run_cancel: Option<Arc<AtomicBool>>,
    /// The one authorization secret shown in clear: its request tab and field.
    pub revealed: Option<(Option<String>, String)>,
    /// The run in progress; answers of any other are ignored.
    pub run_id: Option<String>,
    /// Past runs, read when their list is opened.
    pub runs: Vec<Value>,
    /// The past run being looked at.
    pub viewing: Option<Value>,
    /// Latest collection run progress.
    pub progress: Option<dawsha_http::RunProgress>,
    /// Iterations configured for the collection runner; none means one.
    pub runner_iterations: Option<usize>,
    /// Delay between collection requests in milliseconds.
    pub runner_delay_ms: u64,
    /// Whether the collection runner stops after the first failure.
    pub runner_stop_on_failure: bool,
    /// Request ids excluded from the collection runner.
    pub runner_skipped: Vec<String>,
    /// Explicit request order for the collection runner.
    pub runner_order: Vec<String>,
    /// Optional workspace-confined runner data file.
    pub runner_data_file: Option<String>,
    /// The item awaiting delete confirmation: request id and its preview.
    pub delete_request: Option<(String, Vec<String>)>,
    /// Collection selected for a named delete confirmation.
    pub delete_collection: Option<(String, String)>,
    /// Environment selected for a named delete confirmation.
    pub delete_environment: Option<(String, String)>,
    /// Destination folder id for Move, empty means the collection root.
    pub move_parent: String,
    /// Saved mock servers of the project and their editors.
    pub mocks: super::mocks::Mocks,
    /// The project whose data is in this state; `None` is the personal workspace.
    pub owner: Option<String>,
    /// Runs and late errors of projects that are not on the screen.
    pub parked: super::parked::Parked,
    /// Changes on disk made by another program.
    pub disk_state: DiskState,
    /// Scripts waiting for the person to trust them.
    pub trust_ask: Option<TrustAsk>,
    /// The workspace files as last read or written.
    pub disk: crate::files_load::WorkspaceGuard,
}

/// How the window stands against the workspace files.
#[derive(Debug, Clone, Default)]
pub struct DiskState {
    /// The last look at the files.
    pub checked: Option<std::time::Instant>,
    /// A look or a reload is on its way.
    pub busy: bool,
    /// Edited requests whose file changed under them.
    pub conflicts: Vec<String>,
    /// A change in memory could not be written because the files changed.
    pub held: bool,
    /// The open question.
    pub ask: Option<DiskAsk>,
}

/// A question about replacing one version with the other.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum DiskAsk {
    /// Drop the edits and read the disk.
    Load,
    /// Write the edits over the disk.
    Overwrite,
}

/// The question asked before a collection's scripts run for the first time.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct TrustAsk {
    /// What trusting saves on this computer.
    pub entry: String,
    /// Collection name.
    pub name: String,
    /// The collection run asked, not a single send.
    pub run: bool,
}

/// A drop-down menu of the HTTP workspace.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum HttpMenu {
    /// The request method and kind.
    Method,
    /// The active environment.
    Environment,
    /// The environment quick look.
    QuickLook,
    /// The authorization type.
    AuthType,
    /// The OAuth grant.
    Grant,
    /// The raw body language.
    Language,
    /// Ready-made script lines.
    Snippets,
    /// The generated code's language.
    CodeLanguage,
    /// The workspace folder.
    Workspace,
    /// The History status filter.
    HistoryStatus,
    /// Request tabs that did not fit.
    RequestTabs,
    /// Response tabs that did not fit.
    ResponseTabs,
    /// The History method filter.
    HistoryMethod,
    /// The History sender filter.
    HistoryWho,
    /// The past runs of the runner.
    PastRuns,
    /// The import and export choices.
    Import,
    /// The key list.
    Shortcuts,
}

/// Identifies a request or response pane in the editor split.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum HttpPane {
    /// Request editor pane.
    Request,
    /// Response pane.
    Response,
}

/// Persistent in-memory pane-grid state for both request layouts.
#[derive(Debug, Clone)]
pub struct HttpSplitGrids {
    /// Side-by-side request and response panes.
    pub side: iced::widget::pane_grid::State<HttpPane>,
    /// Vertically stacked request and response panes.
    pub stack: iced::widget::pane_grid::State<HttpPane>,
}

impl Default for HttpSplitGrids {
    fn default() -> Self {
        use iced::widget::pane_grid::{Axis, Configuration, State};
        let side = State::with_configuration(Configuration::Split {
            axis: Axis::Vertical,
            ratio: 0.5,
            a: Box::new(Configuration::Pane(HttpPane::Request)),
            b: Box::new(Configuration::Pane(HttpPane::Response)),
        });
        let stack = State::with_configuration(Configuration::Split {
            axis: Axis::Horizontal,
            ratio: 0.5,
            a: Box::new(Configuration::Pane(HttpPane::Request)),
            b: Box::new(Configuration::Pane(HttpPane::Response)),
        });
        Self { side, stack }
    }
}

/// Saved editor state for an open request tab.
#[derive(Debug, Clone)]
pub struct RequestTabState {
    /// Request collection that owns this tab.
    pub collection_id: String,
    /// Whether this tab is a new request that has not been saved yet.
    pub is_new: bool,
    /// Request editor contents, including edits in the active structured section.
    pub editor_text: String,
    /// Current request section.
    pub section: RequestSection,
    /// Current section editor contents.
    pub section_text: String,
    /// Current script editor contents.
    pub script_text: String,
    /// Current script phase.
    pub script_phase: bool,
    /// Most recent response for this request.
    pub response: Option<Value>,
    /// Active response detail section.
    pub response_tab: ResponseSection,
    /// Whether the response body is shown raw.
    pub response_raw: bool,
    /// Whether the request has unsaved changes.
    pub dirty: bool,
}

/// What a send or token request changed in the workspace. Its values are never printed.
#[derive(Clone)]
pub struct Effects {
    /// The project the work was done for.
    pub owner: Option<String>,
    /// The workspace the work started from.
    pub before: Value,
    /// The workspace as the work left it.
    pub after: Value,
    /// Collection of the request.
    pub collection_id: Option<String>,
    /// Environment of the request.
    pub environment_id: Option<String>,
}

impl std::fmt::Debug for Effects {
    fn fmt(&self, formatter: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        formatter.write_str("Effects")
    }
}

/// A finished send. Its values are never printed.
#[derive(Clone)]
pub struct SendDone {
    /// The send's number.
    pub seq: u64,
    /// The masked response or failure.
    pub response: Result<Value, String>,
    /// The masked request that went out.
    pub request: Value,
    /// Values to keep hidden in history.
    pub secrets: Vec<String>,
    /// Changes made by scripts and OAuth.
    pub effects: Effects,
    /// The cookie jar after the exchange.
    pub cookies: Vec<Value>,
}

impl std::fmt::Debug for SendDone {
    fn fmt(&self, formatter: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        formatter.write_str("SendDone")
    }
}

/// Navigation action that waits for an unsaved request confirmation.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum HttpDiscardAction {
    /// Close the named open tab.
    Close(String),
}

/// Request and response arrangement in the HTTP workspace.
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq)]
pub enum HttpLayout {
    /// Request and response appear side by side.
    #[default]
    Side,
    /// Request and response appear stacked.
    Stack,
    /// Legacy stored code mode, now shown as a request code drawer.
    Code,
}

/// Request editor section.
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq)]
pub enum RequestSection {
    /// Query and path parameters.
    #[default]
    Params,
    /// Request authorization.
    Authorization,
    /// Request headers.
    Headers,
    /// Request body.
    Body,
    /// Pre-request and post-response scripts.
    Scripts,
    /// Request settings.
    Settings,
    /// Earlier calls for this request.
    History,
}

/// Response detail section.
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq)]
pub enum ResponseSection {
    /// Response body.
    #[default]
    Body,
    /// Cookies the response set.
    Cookies,
    /// Response headers.
    Headers,
    /// Script test results.
    Tests,
    /// Response timing.
    Timing,
    /// Request sent to the server.
    Request,
    /// The response against the pinned baseline.
    Diff,
}

/// Workspace data, cookie history, saved HTTP history, layout and code drawer state.
pub type HttpWorkspaceLoad = (Value, Vec<Value>, Vec<Value>, HttpLayout, bool, Value);

/// A section in the HTTP workspace navigation.
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq)]
pub enum HttpPage {
    /// Request collections and the active request.
    #[default]
    Collections,
    /// Environment values and active environment selection.
    Environments,
    /// Completed requests from this window.
    History,
    /// Collection runner controls and latest progress.
    Runner,
    /// Mock listener and its latest calls.
    Mocks,
}

#[path = "http_messages.rs"]
mod http_messages;
pub use http_messages::*;

/// A request document held as its text. A text widget would shape a large body on one line.
#[derive(Debug, Clone, Default)]
pub struct Held(String);

impl Held {
    pub fn new() -> Self {
        Self::default()
    }

    pub fn with_text(text: &str) -> Self {
        Self(text.to_owned())
    }

    pub fn text(&self) -> String {
        self.0.clone()
    }
}
