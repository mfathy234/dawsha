//! Database workspace state and background operations.

mod messages;
mod operations;
mod worker;
pub(super) use messages::update;
pub(super) use operations::{export, run};

use dawsha_db::{discovery::Candidate, query_store::SavedQuery};
use dawsha_db::{
    edit_apply::EditInfo,
    types::{DbColumn, QueryResult},
};
use iced::widget::text_editor;
use serde_json::Value;
use std::path::PathBuf;

/// State shown by the Databases workspace.
#[derive(Debug, Clone)]
pub struct DbState {
    /// Saved public connection records.
    pub connections: Vec<Value>,
    /// Selected connection id.
    pub selected: String,
    /// Current form values.
    pub name: String,
    /// Engine selection.
    pub engine: String,
    /// Host field.
    pub host: String,
    /// Port field.
    pub port: String,
    /// Database field.
    pub database: String,
    /// SQLite file field.
    pub file: String,
    /// Username field.
    pub user: String,
    /// Password field; only sealed by the connection store.
    pub password: String,
    /// Connection string field.
    pub connection_string: String,
    /// Enable TLS for supported network engines.
    pub ssl: bool,
    /// Refuse all writes on this connection.
    pub read_only: bool,
    /// Use SQL Server's Windows account authentication.
    pub auth_windows: bool,
    /// Query editor contents.
    pub editor: text_editor::Content,
    /// Name for the next saved query.
    pub query_name: String,
    /// Current explorer filter.
    pub filter: String,
    /// Schema names.
    pub schemas: Vec<String>,
    /// Table and collection names.
    pub tables: Vec<String>,
    /// Selected schema or database in the explorer.
    pub schema: String,
    /// Selected table whose columns are expanded.
    pub table: String,
    /// Expanded column labels.
    pub columns: Vec<String>,
    /// Live schema metadata for the selected table.
    pub table_columns: Vec<DbColumn>,
    /// Cached table schema question for the selected table.
    pub ask_schema_prompt: Option<String>,
    /// Table metadata used to validate a cell edit.
    pub edit_info: Option<EditInfo>,
    /// Selected row for an in-place edit.
    pub edit_row: Option<usize>,
    /// Selected column for an in-place edit.
    pub edit_column: String,
    /// Draft cell value.
    pub edit_value: String,
    /// Current results page, with 100 rows per page.
    pub page: usize,
    /// Query output rows.
    pub result: Option<QueryResult>,
    /// Readable execution plan returned by Explain.
    pub plan: Option<String>,
    /// Most recent error or status.
    pub status: String,
    /// Whether the latest database query failed.
    pub query_failed: bool,
    /// Operation currently running, used to classify a failed result.
    pub active_op: Option<DbOp>,
    /// Whether a worker request is in progress.
    pub busy: bool,
    /// Saved query names and SQL.
    pub saved: Vec<SavedQuery>,
    /// Recent query history.
    pub history: Vec<String>,
    /// Connection awaiting explicit removal confirmation.
    pub remove_pending: Option<(String, String)>,
    /// Write waiting for confirmation, with its connection and statement kind.
    pub write_pending: Option<(String, String, String)>,
    /// Whether the current query request has a one-shot write approval.
    pub write_confirmed: bool,
    /// Saved query waiting for delete confirmation.
    pub saved_remove_pending: Option<(String, String)>,
    /// Saved query selected for rename through the query name field.
    pub rename_saved: Option<String>,
    /// Whether the local discovery choices are open.
    pub discovery_open: bool,
    /// Local database candidates, not yet connected.
    pub candidates: Vec<Candidate>,
    /// Whether history clearing awaits confirmation.
    pub clear_history_pending: bool,
    /// Current project root for database file confinement and local discovery.
    pub project_root: Option<PathBuf>,
}

impl Default for DbState {
    fn default() -> Self {
        Self {
            connections: Vec::new(),
            selected: String::new(),
            name: String::new(),
            engine: "sqlite".into(),
            host: "localhost".into(),
            port: "5432".into(),
            database: String::new(),
            file: String::new(),
            user: String::new(),
            password: String::new(),
            connection_string: String::new(),
            ssl: false,
            read_only: false,
            auth_windows: false,
            editor: text_editor::Content::new(),
            query_name: "Saved query".into(),
            filter: String::new(),
            schemas: Vec::new(),
            tables: Vec::new(),
            schema: String::new(),
            table: String::new(),
            columns: Vec::new(),
            table_columns: Vec::new(),
            ask_schema_prompt: None,
            edit_info: None,
            edit_row: None,
            edit_column: String::new(),
            edit_value: String::new(),
            page: 0,
            result: None,
            plan: None,
            status: "Loading connections…".into(),
            query_failed: false,
            active_op: None,
            busy: false,
            saved: Vec::new(),
            history: Vec::new(),
            remove_pending: None,
            write_pending: None,
            write_confirmed: false,
            saved_remove_pending: None,
            rename_saved: None,
            discovery_open: false,
            candidates: Vec::new(),
            clear_history_pending: false,
            project_root: None,
        }
    }
}

/// User actions for the database workspace.
#[derive(Debug, Clone)]
pub enum DbMsg {
    /// Load the saved connection list.
    Load,
    /// Change a form field.
    Field(&'static str, String),
    /// Change a boolean connection option.
    Toggle(&'static str, bool),
    /// Select and open a saved connection for editing.
    Select(String),
    /// Put a saved statement into the query editor.
    SetQuery(String),
    /// Select a result cell for editing.
    EditCell(usize, String),
    /// Change the draft cell value.
    CellValue(String),
    /// Discard the draft cell edit.
    DiscardCell,
    /// Change the visible results page.
    Page(bool),
    /// Expand a table or collection in the explorer.
    Table(String),
    /// Select a schema, database or collection group.
    Schema(String),
    /// Ask to remove a named connection.
    AskRemove(String),
    /// Confirm or cancel connection removal.
    ConfirmRemove(bool),
    /// Ask before running a statement classified as a write.
    ConfirmWrite(bool),
    /// Select a local candidate to prefill the form.
    PickCandidate(usize),
    /// Ask before deleting a saved query.
    AskSavedRemove(String),
    /// Confirm or cancel saved query deletion.
    ConfirmSavedRemove(bool),
    /// Select a saved query for rename.
    RenameSaved(String),
    /// Ask before clearing this connection's history.
    AskClearHistory,
    /// Confirm or cancel history clearing.
    ConfirmClearHistory(bool),
    /// Save the current result grid in one of Electron's export formats.
    Export(dawsha_db::export::ExportFormat),
    /// Change the query editor.
    Edit(text_editor::Action),
    /// Start a database operation off the UI thread.
    Run(DbOp),
    /// Receive a completed worker request.
    Finished(Box<DbResult>),
}

/// Background database actions.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum DbOp {
    /// Read saved connections.
    Load,
    /// Open saved connection details.
    Edit,
    /// Check connection details.
    Test,
    /// Save connection details.
    Save,
    /// Remove a confirmed connection.
    Remove,
    /// Load the explorer tree.
    Explore,
    /// Execute the editor statement.
    Query,
    /// Cancel the active statement.
    Cancel,
    /// Request a read-only query plan.
    Explain,
    /// Save the current statement.
    SaveQuery,
    /// Load saved statements.
    LoadSaved,
    /// Load recent statement history.
    LoadHistory,
    /// Load table column metadata.
    Columns,
    /// Preview a selected table.
    Preview,
    /// Apply a parameterized cell update.
    SaveCell,
    /// Discover local database candidates without connecting.
    Discover,
    /// Delete a confirmed saved query.
    DeleteQuery,
    /// Clear confirmed connection history.
    ClearHistory,
}

/// Result from one background database action.
#[derive(Debug, Clone)]
pub struct DbResult {
    result: Result<DbPayload, String>,
}

#[derive(Debug, Clone)]
enum DbPayload {
    Connections(Vec<Value>),
    Saved(Vec<SavedQuery>),
    Connection(Value),
    Explore(Vec<String>, Vec<String>),
    Columns {
        connection: String,
        schema: String,
        table: String,
        columns: Vec<DbColumn>,
    },
    History(Vec<String>),
    TableResult {
        connection: String,
        schema: String,
        table: String,
        result: QueryResult,
        info: EditInfo,
    },
    Query(QueryResult),
    /// Readable query plan.
    Plan(String),
    Status(String),
    Candidates(Vec<Candidate>),
}
