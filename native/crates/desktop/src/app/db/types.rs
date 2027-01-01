//! Messages, worker jobs and worker answers of the Databases workspace.

use super::ConnectionForm;
use dawsha_db::{
    discovery::Candidate,
    edit_apply::{Change, EditInfo},
    export::ExportFormat,
    query_history::HistoryEntry,
    query_store::SavedQuery,
    types::{DbTable, QueryResult},
};
use iced::widget::text_editor;
use serde_json::Value;

/// The export formats in menu order, with their names.
pub const COPY_FORMATS: [(ExportFormat, &str); 4] = [
    (ExportFormat::Csv, "CSV"),
    (ExportFormat::Json, "JSON"),
    (ExportFormat::Markdown, "Markdown table"),
    (ExportFormat::Sql, "SQL INSERT statements"),
];

/// What a right-click menu was opened on.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Context {
    /// A table of the list.
    Table(String),
    /// A grid cell: row id and column.
    Cell(usize, usize),
}

/// The open right-click menu.
#[derive(Debug, Clone)]
pub struct ContextMenu {
    /// What it acts on.
    pub on: Context,
    /// Whether the keyboard opened it.
    pub keyboard: bool,
    /// The choice the keyboard is on.
    pub current: usize,
}

/// A menu of the workspace.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum DbMenu {
    /// The connection picker.
    Connections,
    /// The databases of the server.
    Database,
    /// Schemas.
    Schema,
    /// Saved queries.
    Saved,
    /// Recent statements.
    History,
    /// Export of the shown rows.
    Export,
    /// The sessions "Ask agent" can add to.
    Agent,
    /// The pane's table picker.
    Tables,
    /// The pane's own menu.
    Pane,
    /// The pane's servers and databases.
    Pick,
    /// Left or right of the terminals.
    PaneMove,
    /// The sessions "Put in terminal" can add to.
    Put,
}

/// The dialog that names a saved query.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct SaveDialog {
    /// The statement being saved.
    pub sql: String,
    /// The name typed.
    pub name: String,
}

/// A question waiting for an answer.
#[derive(Debug, Clone, PartialEq)]
pub enum Confirm {
    /// Remove a saved connection.
    RemoveConnection { id: String, name: String },
    /// Run a statement that may change data.
    Write { doc: u64, sql: String },
    /// Turn off read only for a saved connection.
    AllowChanges { id: String, name: String },
    /// Delete a saved query.
    DeleteSaved { id: String, name: String },
    /// Replace the saved query of the same name.
    ReplaceSaved {
        id: String,
        name: String,
        sql: String,
    },
    /// Forget the statements run on this connection.
    ClearHistory,
    /// Delete a row when the changes are saved.
    DeleteRow { doc: u64, row: usize },
    /// Run a query again over pending changes.
    Rerun { doc: u64, sql: String },
    /// Drop the pending changes.
    Discard { doc: u64 },
    /// Close a tab that holds pending changes.
    CloseDoc { doc: u64 },
    /// Read the rows again over pending changes.
    Reload { doc: u64 },
    /// Switch connection, closing tabs that hold pending changes.
    Switch { id: String, database: String },
    /// Export INSERT statements of a clipped result.
    Clipped { save: bool },
    /// Write the pending changes of a document.
    Save { doc: u64 },
    /// Show something else in the pane, dropping the pending changes of the shown document.
    PaneSwitch { doc: u64, to: PaneTarget },
    /// Close the pane, dropping every pending change.
    ClosePane,
}

/// What the pane can show in place of the shown document.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum PaneTarget {
    /// A table of the connection.
    Table(String),
    /// An open document.
    Doc(u64),
    /// A query on the shown table.
    Query,
    /// An empty query.
    NewQuery,
}

/// Actions on a grid and its document.
#[derive(Debug, Clone)]
pub enum GridMsg {
    /// Show rows or columns.
    Mode(super::Mode),
    /// Filter the loaded rows.
    Filter(String),
    /// Read the rows again.
    Reload,
    /// Add a row.
    AddRow,
    /// Sort by a column header.
    Sort(usize),
    /// Start dragging a column edge.
    ResizeStart(usize),
    /// The pointer moved over the grid while dragging.
    PointerMoved(f32),
    /// The drag ended.
    PointerReleased,
    /// The rows were scrolled.
    Scrolled(f32, f32),
    /// Pick a cell.
    Pick(usize, usize),
    /// Edit a cell.
    Edit(usize, usize),
    /// Text typed in the edited cell.
    CellText(text_editor::Action),
    /// Keep the typed value.
    Commit,
    /// Drop the typed value.
    Cancel,
    /// Keep the value and edit the next cell, or the one before.
    Tab(bool),
    /// Set the picked cell to NULL.
    SetNull,
    /// Ask to delete a row.
    AskDelete(usize),
    /// Take back a delete.
    Undo(usize),
    /// The pointer is over a row.
    Hover(usize),
    /// Show or hide the SQL preview.
    ShowSql(bool),
    /// Show the whole value of a cell.
    Inspect(usize, usize),
    /// Ask to drop the pending changes.
    Discard,
    /// Save the pending changes.
    Save,
    /// Select a row by its number; Shift selects from the last one picked.
    SelectRow(usize),
    /// Select no rows.
    ClearRows,
    /// The pointer left a row.
    Unhover(usize),
}

/// User actions for the database workspace.
#[derive(Debug, Clone)]
pub enum DbMsg {
    /// Open the new connection dialog.
    OpenForm,
    /// Open the dialog on a saved connection.
    EditConnection(String),
    /// Close the connection dialog.
    CloseForm,
    /// Change a form field.
    Field(&'static str, String),
    /// Change a form option.
    Toggle(&'static str, bool),
    /// Change the selected connection's read only setting.
    ReadOnly(bool),
    /// Select details or connection string.
    ConnectionMode(bool),
    /// Browse for an SQLite file.
    BrowseFile,
    /// The file the system picker returned.
    FilePicked(Option<String>),
    /// Test the dialog's values.
    Test,
    /// Save the dialog's values.
    Save,
    /// Look for local databases.
    Discover,
    /// Fill the dialog from a discovered database.
    PickCandidate(usize),
    /// Close the discovery choices.
    CloseDiscovery,
    /// Read the saved connections again.
    Load,
    /// Open or close a menu.
    Menu(Option<DbMenu>),
    /// Use a saved connection.
    SwitchConnection(String),
    /// Ask to remove a saved connection.
    AskRemove(String),
    /// Use a database of the server.
    SelectDatabase(String),
    /// Use a schema.
    SelectSchema(String),
    /// Change the table filter.
    Filter(String),
    /// Read the tables again.
    RefreshTables,
    /// Unfold or fold a table's columns.
    ToggleTable(String),
    /// Show a table; `true` keeps its tab.
    OpenTable(String, bool),
    /// Open an empty query.
    NewQuery,
    /// Open a query on the shown table.
    QueryTable,
    /// Show a document.
    Activate(u64),
    /// Keep a preview tab.
    Keep(u64),
    /// Close a document.
    Close(u64),
    /// Edit the SQL.
    Edit(text_editor::Action),
    /// Run the selection or the statement at the cursor.
    Run,
    /// Stop the running statement.
    Stop,
    /// Plan the statement without running it.
    Explain,
    /// A right press on a table or a cell.
    Context(Context),
    /// Where the last right press landed in the workspace.
    ContextAt(f32, f32),
    /// Shift+F10 or the Menu key.
    ContextKey,
    /// The arrow keys in the menu: true moves down.
    ContextStep(bool),
    /// A choice of the menu.
    ContextRun(Box<DbMsg>),
    /// Enter in the menu.
    ContextEnter,
    /// The menu is dismissed.
    ContextClose,
    /// A new query on the named table.
    QueryNamed(String),
    /// "Ask agent" on the shown table.
    AskAgent,
    /// Ask an agent about the failed query shown.
    AskError,
    /// Add the question to the session in this pane.
    AskSession(usize),
    /// Start this launcher and add the question to it.
    AskNew(usize),
    /// Resize the editor.
    ResizeEditor(f32),
    /// The SQL editor was scrolled to this offset.
    EditorScrolled(f32),
    /// Ask for a name to save the query under.
    AskSave,
    /// The name typed.
    SaveName(String),
    /// Save under the typed name.
    ConfirmSave,
    /// Close the save dialog.
    CloseSave,
    /// Put a saved query in the editor.
    UseSaved(String),
    /// Ask to delete a saved query.
    AskDeleteSaved(String),
    /// Put a recent statement in the editor.
    UseHistory(usize),
    /// Ask to forget the history.
    AskClearHistory,
    /// Act on a grid.
    Grid(GridMsg),
    /// Copy (`false`) or save (`true`) the shown rows.
    Export(ExportFormat, bool),
    /// Put text on the clipboard.
    CopyText(String),
    /// The export finished, with a message for the document.
    Exported(u64, Result<String, String>),
    /// Close the whole-value dialog.
    CloseInspect,
    /// Answer the open confirmation.
    Answer(bool),
    /// Open a connection, and optionally `/table`, as a person's clicks would.
    Demo(String),
    /// An agent's request, or the person's answer to one.
    Agent(Box<super::AgentMsg>),
    /// A worker finished.
    Finished(Box<DbResult>),
    /// The pane beside the terminals.
    Beside(super::beside::BesideMsg),
}

/// Background database work.
#[derive(Debug, Clone, PartialEq)]
pub enum DbOp {
    /// Read saved connections.
    Load,
    /// Read one connection for the dialog.
    Edit,
    /// Check connection details.
    Test(Box<ConnectionForm>),
    /// Save connection details.
    Save(Box<ConnectionForm>),
    /// Remove the connection.
    Remove,
    /// Change the saved connection's read only setting.
    ReadOnly { on: bool },
    /// Read the databases of the connection in use.
    Catalogs,
    /// Read the databases of a server that need not be the one in use.
    Listing { connection: String },
    /// Read schemas and tables.
    Explore { schema: String, filter: String },
    /// Read a table's columns.
    Columns { schema: String, table: String },
    /// Read a table's first rows.
    Preview { schema: String, table: String },
    /// Run a statement; `write` carries the person's confirmation.
    Query { sql: String, write: bool },
    /// Run an agent's read, with the read-only option on whatever the connection's setting is.
    AgentRead { sql: String },
    /// Plan a statement.
    Explain { sql: String },
    /// Stop the statement of a request.
    Cancel { request: u64 },
    /// Save pending changes in one transaction.
    Apply {
        schema: String,
        table: String,
        info: Box<EditInfo>,
        changes: Vec<Change>,
    },
    /// Save a query.
    SaveQuery {
        name: String,
        sql: String,
        update: Option<String>,
    },
    /// Read saved queries.
    LoadSaved,
    /// Read recent statements.
    LoadHistory,
    /// Delete a saved query.
    DeleteSaved(String),
    /// Forget the history.
    ClearHistory,
    /// Look for local databases.
    Discover,
}

/// Which request an answer belongs to.
#[derive(Debug, Clone, PartialEq, Eq, Default)]
pub struct Tag {
    /// The request number.
    pub request: u64,
    /// The connection it was made on.
    pub connection: String,
    /// The document that asked, when one did.
    pub doc: Option<u64>,
}

/// What a worker produced.
#[derive(Debug, Clone)]
pub enum DbPayload {
    /// The saved connections.
    Connections(Vec<Value>),
    /// The saved connections and the id just saved.
    ConnectionSaved(Vec<Value>, String, bool),
    /// One connection with its secrets.
    Connection(Value),
    /// A message for the dialog.
    Status(String),
    /// A server's databases, and the one its saved details name.
    Catalogs(Vec<String>, String),
    /// Schemas, the chosen one and its tables.
    Explore(Vec<String>, String, Vec<DbTable>, bool),
    /// A table's columns.
    Columns(EditInfo),
    /// A table's rows and columns.
    Preview(QueryResult, Option<EditInfo>),
    /// A Redis key's rows, edit metadata and type details.
    KeyPreview(
        QueryResult,
        Option<EditInfo>,
        dawsha_db::redis_edit::RedisKeyInfo,
    ),
    /// The rows of a statement, and whether the history has it.
    Query(QueryResult, Option<EditInfo>, bool),
    /// A readable plan and the time it took.
    Plan(String),
    /// Changes saved.
    Applied(usize),
    /// Saved queries.
    Saved(Vec<SavedQuery>),
    /// Recent statements.
    History(Vec<HistoryEntry>),
    /// Local databases.
    Candidates(Vec<Candidate>),
    /// Nothing to show.
    Done,
}

/// A worker's answer.
#[derive(Debug, Clone)]
pub struct DbResult {
    /// The work that was asked for.
    pub op: DbOp,
    /// The request it belongs to.
    pub tag: Tag,
    /// The payload, or why it failed.
    pub outcome: Result<DbPayload, String>,
    /// The index of the change the server refused.
    pub failed_change: Option<usize>,
}
