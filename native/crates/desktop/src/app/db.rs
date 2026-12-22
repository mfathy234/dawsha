//! Database workspace state and background operations.

mod messages;
mod operations;
mod worker;
pub(super) use messages::update;
pub(super) use operations::{export, run};

use dawsha_db::{discovery::Candidate, query_store::SavedQuery};
use dawsha_db::{
    edit_apply::EditInfo,
    types::{DbTable, QueryResult},
};
use iced::widget::text_editor;
use serde_json::Value;
use std::collections::HashMap;
use std::path::PathBuf;

/// Converts table and view catalog rows into filtered explorer objects.
pub fn explorer_objects(result: &QueryResult, filter: &str) -> Vec<DbTable> {
    let filter = filter.to_lowercase();
    result
        .rows
        .iter()
        .filter_map(|row| {
            let name = row.first()?.as_str()?;
            let kind = row.get(1)?.as_str()?;
            name.to_lowercase().contains(&filter).then(|| DbTable {
                name: name.to_owned(),
                kind: kind.to_owned(),
            })
        })
        .collect()
}

/// State shown by the Databases workspace.
#[derive(Debug, Clone)]
pub struct DbState {
    /// Saved public connection records.
    pub connections: Vec<Value>,
    /// Selected connection id.
    pub selected: String,
    /// Currently selected document tab.
    pub active_document: DbDocument,
    /// Independent SQL query documents for the selected connection.
    pub query_tabs: Vec<QueryTab>,
    /// Active SQL query document id.
    pub active_query_id: u64,
    /// Next SQL query document id.
    pub next_query_id: u64,
    /// Accessible SQL Server catalogs for the selected connection.
    pub database_catalogs: Vec<String>,
    /// Whether the SQL Server catalog picker is open.
    pub catalog_menu_open: bool,
    /// Editor height above query results, in pixels.
    pub query_editor_height: f32,
    /// Table documents opened on the selected connection.
    pub open_tables: Vec<String>,
    /// Current form values.
    pub name: String,
    /// Engine selection.
    pub engine: String,
    /// Host field.
    pub host: String,
    /// Port field.
    pub port: String,
    /// Whether the person has changed the engine's default port.
    pub port_user_changed: bool,
    /// Database field.
    pub database: String,
    /// Currently selected SQL Server catalog for the active connection.
    pub selected_database: String,
    /// In-memory SQL Server catalog selection by connection id.
    pub database_by_connection: HashMap<String, String>,
    /// SQLite file field.
    pub file: String,
    /// Username field.
    pub user: String,
    /// Password field; only sealed by the connection store.
    pub password: String,
    /// Connection string field.
    pub connection_string: String,
    /// Whether the connection string editor is selected instead of individual details.
    pub connection_string_mode: bool,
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
    pub tables: Vec<DbTable>,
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
    /// Column and complete value shown after selecting a clipped cell.
    pub inspected_cell: Option<(String, String)>,
    /// Current results page, with 100 rows per page.
    pub page: usize,
    /// Query output rows.
    pub result: Option<QueryResult>,
    /// Readable execution plan returned by Explain.
    pub plan: Option<String>,
    /// Most recent error or status.
    pub status: String,
    /// Whether a worker request is in progress.
    pub busy: bool,
    /// Whether a query or plan is currently running and can be cancelled.
    pub query_running: bool,
    /// Error and operation for the database document that failed, when it can be retried.
    pub document_error: Option<(DbOp, String)>,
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
    /// Whether the connection editor dialog is open.
    pub connection_dialog_open: bool,
    /// Whether the open connection dialog edits an existing connection.
    pub editing_connection: bool,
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
            active_document: DbDocument::Query,
            query_tabs: vec![QueryTab::new(1)],
            active_query_id: 1,
            next_query_id: 2,
            database_catalogs: Vec::new(),
            catalog_menu_open: false,
            query_editor_height: 220.0,
            open_tables: Vec::new(),
            name: String::new(),
            engine: "sqlite".into(),
            host: "localhost".into(),
            port: "5432".into(),
            port_user_changed: false,
            database: String::new(),
            selected_database: String::new(),
            database_by_connection: HashMap::new(),
            file: String::new(),
            user: String::new(),
            password: String::new(),
            connection_string: String::new(),
            connection_string_mode: false,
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
            inspected_cell: None,
            page: 0,
            result: None,
            plan: None,
            status: "Loading connections…".into(),
            busy: false,
            query_running: false,
            document_error: None,
            saved: Vec::new(),
            history: Vec::new(),
            remove_pending: None,
            write_pending: None,
            write_confirmed: false,
            saved_remove_pending: None,
            rename_saved: None,
            discovery_open: false,
            connection_dialog_open: false,
            editing_connection: false,
            candidates: Vec::new(),
            clear_history_pending: false,
            project_root: None,
        }
    }
}

/// Saved state for one SQL query document.
#[derive(Debug, Clone)]
pub struct QueryTab {
    /// Stable document id for its lifetime.
    pub id: u64,
    /// SQL text retained while another document is active.
    pub sql: String,
    /// Result rows retained while another document is active.
    pub result: Option<QueryResult>,
    /// Explain output retained while another document is active.
    pub plan: Option<String>,
    /// Query or plan error retained for retry in this document.
    pub error: Option<(DbOp, String)>,
}

impl QueryTab {
    fn new(id: u64) -> Self {
        Self {
            id,
            sql: String::new(),
            result: None,
            plan: None,
            error: None,
        }
    }
}

impl DbState {
    /// Selects a catalog returned by the SQL Server catalog reader and resets explorer selection.
    pub fn select_database(&mut self, database: &str) -> bool {
        let is_sql_server = self
            .connections
            .iter()
            .find(|connection| connection["id"].as_str() == Some(&self.selected))
            .and_then(|connection| connection["engine"].as_str())
            == Some("sqlserver");
        let selected = if self.selected_database.is_empty() {
            &self.database
        } else {
            &self.selected_database
        };
        if !is_sql_server
            || database == selected
            || !self.database_catalogs.iter().any(|name| name == database)
        {
            self.catalog_menu_open = false;
            return false;
        }
        self.save_active_query();
        self.selected_database = database.to_owned();
        self.database_by_connection
            .insert(self.selected.clone(), database.to_owned());
        self.schemas.clear();
        self.tables.clear();
        self.columns.clear();
        self.schema.clear();
        self.table.clear();
        self.open_tables.clear();
        self.edit_info = None;
        self.edit_row = None;
        self.result = None;
        self.plan = None;
        self.document_error = None;
        for tab in &mut self.query_tabs {
            tab.result = None;
            tab.plan = None;
            tab.error = None;
        }
        self.active_document = DbDocument::Query;
        self.catalog_menu_open = false;
        true
    }

    /// Switches to a saved connection and resets its explorer and open document state.
    pub fn switch_connection(&mut self, id: &str) -> bool {
        if id == self.selected
            || !self
                .connections
                .iter()
                .any(|connection| connection["id"].as_str() == Some(id))
        {
            return false;
        }
        self.selected = id.to_owned();
        self.query_tabs = vec![QueryTab::new(1)];
        self.active_query_id = 1;
        self.next_query_id = 2;
        self.editor = text_editor::Content::new();
        self.active_document = DbDocument::Query;
        self.open_tables.clear();
        self.schemas.clear();
        self.tables.clear();
        self.schema.clear();
        self.table.clear();
        self.columns.clear();
        self.edit_info = None;
        self.edit_row = None;
        self.result = None;
        self.plan = None;
        self.document_error = None;
        self.database_catalogs.clear();
        self.catalog_menu_open = false;
        self.connection_dialog_open = false;
        self.editing_connection = false;
        true
    }

    /// Sets the query editor height within the supported resize range.
    pub fn resize_query_editor(&mut self, height: f32) {
        if height.is_finite() {
            self.query_editor_height = height.clamp(90.0, 680.0);
        }
    }

    /// Opens a new empty query document and returns its id.
    pub fn new_query_tab(&mut self) -> Option<u64> {
        self.save_active_query();
        let id = self.next_query_id;
        self.next_query_id = id.checked_add(1)?;
        self.query_tabs.push(QueryTab::new(id));
        self.active_query_id = id;
        self.active_document = DbDocument::Query;
        self.editor = text_editor::Content::new();
        self.result = None;
        self.plan = None;
        self.document_error = None;
        self.query_name = "Saved query".into();
        Some(id)
    }

    /// Selects an existing query document, retaining the active document's text and results.
    pub fn select_query_tab(&mut self, id: u64) -> bool {
        if !self.query_tabs.iter().any(|tab| tab.id == id) {
            return false;
        }
        self.save_active_query();
        self.active_query_id = id;
        self.active_document = DbDocument::Query;
        if let Some(tab) = self.query_tabs.iter().find(|tab| tab.id == id) {
            self.editor = text_editor::Content::with_text(&tab.sql);
            self.result = tab.result.clone();
            self.plan = tab.plan.clone();
            self.document_error = tab.error.clone();
        }
        true
    }

    /// Closes a query document when at least one other document remains.
    pub fn close_query_tab(&mut self, id: u64) -> bool {
        if self.query_tabs.len() <= 1 || !self.query_tabs.iter().any(|tab| tab.id == id) {
            return false;
        }
        let was_active = self.active_document == DbDocument::Query && self.active_query_id == id;
        self.save_active_query();
        let index = self.query_tabs.iter().position(|tab| tab.id == id);
        self.query_tabs.retain(|tab| tab.id != id);
        if self.active_query_id == id {
            let next = index
                .and_then(|at| self.query_tabs.get(at).or_else(|| self.query_tabs.last()))
                .map(|tab| tab.id);
            if let Some(next) = next {
                if was_active {
                    return self.select_query_tab(next);
                }
                self.active_query_id = next;
            }
        }
        true
    }

    /// Stores the visible SQL, results, plan and error into the active query document.
    pub fn save_active_query(&mut self) {
        if self.active_document != DbDocument::Query {
            return;
        }
        if let Some(tab) = self
            .query_tabs
            .iter_mut()
            .find(|tab| tab.id == self.active_query_id)
        {
            tab.sql = self.editor.text();
            tab.result = self.result.clone();
            tab.plan = self.plan.clone();
            tab.error = self.document_error.clone();
        }
    }
}

/// User actions for the database workspace.
#[derive(Debug, Clone)]
pub enum DbMsg {
    /// Open the new connection dialog.
    OpenForm,
    /// Close the connection editor dialog.
    CloseForm,
    /// Select the SQL query document.
    QueryDocument,
    /// Select an existing SQL query document.
    SelectQueryDocument(u64),
    /// Close an SQL query document.
    CloseQueryDocument(u64),
    /// Resize the query editor above its results.
    ResizeQueryEditor(f32),
    /// Open or close the SQL Server catalog picker.
    ToggleCatalogs,
    /// Select a SQL Server database catalog.
    SelectDatabase(String),
    /// Close one table document.
    CloseTableDocument(String),
    /// Browse for an SQLite file.
    BrowseFile,
    /// Receive the SQLite file selected by the system picker.
    FilePicked(Option<String>),
    /// Load the saved connection list.
    Load,
    /// Change a form field.
    Field(&'static str, String),
    /// Change a boolean connection option.
    Toggle(&'static str, bool),
    /// Select details or connection-string mode.
    ConnectionMode(bool),
    /// Select and open a saved connection for editing.
    Select(String),
    /// Switch to a saved connection from the connection bar.
    SwitchConnection(String),
    /// Put a saved statement into the query editor.
    SetQuery(String),
    /// Select a result cell for editing.
    EditCell(usize, String),
    /// Show the complete value in a result cell.
    InspectCell(String, String),
    /// Close the complete-value dialog.
    CloseInspectCell,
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
    Finished(DbResult),
}

/// Kind of database document currently shown in the editor area.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub enum DbDocument {
    /// SQL query editor and result grid.
    #[default]
    Query,
    /// Table rows, editing and paging.
    Table,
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
    /// Load the accessible SQL Server database catalog list.
    Catalogs,
}

/// Result from one background database action.
#[derive(Debug, Clone)]
pub struct DbResult {
    /// Operation that produced this result; exports have no document operation.
    pub op: Option<DbOp>,
    result: Result<DbPayload, String>,
}

#[derive(Debug, Clone)]
enum DbPayload {
    Connections(Vec<Value>),
    ConnectionSaved(Vec<Value>),
    Saved(Vec<SavedQuery>),
    Connection(Value),
    Explore(Vec<String>, Vec<DbTable>),
    Catalogs(Vec<String>),
    Columns(Vec<String>),
    History(Vec<String>),
    TableResult(QueryResult, EditInfo),
    Query(QueryResult),
    /// Readable query plan.
    Plan(String),
    Status(String),
    Candidates(Vec<Candidate>),
}
