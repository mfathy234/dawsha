//! Database workspace state and background operations.

mod messages;
mod operations;
mod worker;
pub(super) use messages::update;
pub(super) use operations::run;

use dawsha_db::{edit_apply::EditInfo, types::QueryResult};
use iced::widget::text_editor;
use serde_json::Value;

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
    /// Most recent error or status.
    pub status: String,
    /// Whether a worker request is in progress.
    pub busy: bool,
    /// Saved query names and SQL.
    pub saved: Vec<(String, String)>,
    /// Recent query history.
    pub history: Vec<String>,
    /// Connection awaiting explicit removal confirmation.
    pub remove_pending: Option<(String, String)>,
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
            edit_info: None,
            edit_row: None,
            edit_column: String::new(),
            edit_value: String::new(),
            page: 0,
            result: None,
            status: "Loading connections…".into(),
            busy: false,
            saved: Vec::new(),
            history: Vec::new(),
            remove_pending: None,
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
    /// Change the query editor.
    Edit(text_editor::Action),
    /// Start a database operation off the UI thread.
    Run(DbOp),
    /// Receive a completed worker request.
    Finished(DbResult),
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
}

/// Result from one background database action.
#[derive(Debug, Clone)]
pub struct DbResult {
    result: Result<DbPayload, String>,
}

#[derive(Debug, Clone)]
enum DbPayload {
    Connections(Vec<Value>),
    Saved(Vec<(String, String)>),
    Connection(Value),
    Explore(Vec<String>, Vec<String>),
    Columns(Vec<String>),
    History(Vec<String>),
    TableResult(QueryResult, EditInfo),
    Query(QueryResult),
    Status(String),
}
