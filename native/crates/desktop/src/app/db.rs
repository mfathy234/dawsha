//! State of the Databases workspace: connections, the explorer and the open documents.

pub(crate) mod agents;
mod answers;
mod arrived;
mod ask;
pub(crate) mod beside;
mod beside_room;
mod beside_rows;
pub(crate) mod beside_watch;
mod context;
mod discover;
mod doc;
mod export;
mod finished;
mod form;
mod grid_update;
mod keys;
mod leave;
mod messages;
mod operations;
mod pick;
mod queries;
pub mod rows_text;
mod run;
mod save;
mod source;
mod types;
mod worker;

pub use agents::{AgentMsg, DbAgents, Question, Refused, ARM_AFTER};
pub(crate) use ask::{picked as ask_table, sessions as ask_sessions};
pub use beside::{Beside, BesideMsg, Down, PaneUi};
pub use beside_room::{Columns, SWITCH};
pub(crate) use beside_rows::chosen as put_rows;
pub(crate) use context::{entries as context_entries, Entry as ContextEntry};
pub use doc::{CellEdit, Doc, DocError, DocKind, Grid, Mode, Resize};
pub use form::{AgentsChoice, ConnectionForm};
pub use grid_update::CELL_ID as CELL_TEXT_ID;
pub(crate) use grid_update::{follow_ids, CELL_ID};
pub(super) use keys::{dismiss, key};
pub(crate) use leave::changes_to;
pub(super) use messages::update;
pub(crate) use pick::{current_database, pick_key, pick_open};
pub use pick::{
    pick_lines, Pick, PickLine, PickMsg, PickRow, PICK_FIELD, PICK_HEIGHT, PICK_LIST, PICK_ROW,
};
pub(super) use run::load;
pub use types::{
    Confirm, Context, ContextMenu, DbMenu, DbMsg, DbOp, DbPayload, DbResult, GridMsg, PaneTarget,
    SaveDialog, Tag, COPY_FORMATS,
};

use dawsha_db::{discovery::Candidate, query_history::HistoryEntry, query_store::SavedQuery};
use dawsha_db::{
    edit_apply::EditInfo,
    types::{DbTable, QueryResult},
};
use serde_json::Value;
use std::collections::HashMap;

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

/// What the Databases screen shows.
#[derive(Debug)]
pub struct DbState {
    /// The open right-click menu.
    pub context: Option<ContextMenu>,
    /// Where the last right press landed in the workspace.
    pub pointer: (f32, f32),
    /// Saved public connection records.
    pub connections: Vec<Value>,
    /// Whether the saved connections have been read once.
    pub loaded: bool,
    /// Why the saved connections could not be read.
    pub load_error: Option<String>,
    /// Selected connection id.
    pub selected: String,
    /// Open tables and queries.
    pub docs: Vec<Doc>,
    /// The document on screen.
    pub active: Option<u64>,
    /// Next document id.
    pub next_doc: u64,
    /// Query tabs opened on this connection.
    pub query_count: u64,
    /// The last request number handed out.
    pub request: u64,
    /// The newest explorer request; older answers are dropped.
    pub explore_request: u64,
    /// The newest connection dialog request.
    pub form_request: u64,
    /// SQL Server catalogs of the selected connection.
    pub database_catalogs: Vec<String>,
    /// SQL Server catalog in use.
    pub selected_database: String,
    /// The catalog last chosen for each connection.
    pub database_by_connection: HashMap<String, String>,
    /// Schema names.
    pub schemas: Vec<String>,
    /// Selected schema.
    pub schema: String,
    /// Tables of the schema.
    pub tables: Vec<DbTable>,
    /// Whether Redis scanning stopped before the key list was complete.
    pub explorer_more: bool,
    /// Whether the table list is being read.
    pub exploring: bool,
    /// Why the explorer could not be read.
    pub explorer_error: Option<String>,
    /// Table filter.
    pub filter: String,
    /// Tables whose columns are unfolded.
    pub expanded: Vec<String>,
    /// Columns read for unfolded tables.
    pub table_columns: HashMap<String, Result<EditInfo, String>>,
    /// The open menu.
    pub menu: Option<DbMenu>,
    /// Saved queries of the selected connection.
    pub saved: Vec<SavedQuery>,
    /// Why the saved queries could not be read.
    pub saved_error: Option<String>,
    /// Recent statements of the selected connection.
    pub history: Vec<HistoryEntry>,
    /// Why the history could not be read.
    pub history_error: Option<String>,
    /// The dialog that names a saved query.
    pub save_dialog: Option<SaveDialog>,
    /// A column name and whole value shown in a dialog.
    pub inspect: Option<(String, String)>,
    /// The open confirmation.
    pub confirm: Option<Confirm>,
    /// Whether the SQL preview is shown under a grid.
    pub show_sql: bool,
    /// Height of the SQL editor.
    pub query_editor_height: f32,
    /// The connection dialog's values.
    pub form: ConnectionForm,
    /// Whether the connection dialog is open.
    pub connection_dialog_open: bool,
    /// Whether the dialog edits an existing connection.
    pub editing_connection: bool,
    /// Whether the dialog is testing or saving.
    pub busy: bool,
    /// The connection dialog's and the screen's message.
    pub status: String,
    /// The status that reports a failure; the form draws it as an error while it still shows.
    pub status_error: String,
    /// Whether the local discovery choices are open.
    pub discovery_open: bool,
    /// Local database candidates.
    pub candidates: Vec<Candidate>,
    /// A connection and table to open at start, for screenshots and demos.
    pub demo: Option<(String, Option<String>)>,
    /// What the pane beside the terminals holds while it is open.
    pub pane: PaneUi,
    /// The quick choice of a server and a database.
    pub pick: Pick,
    /// What agents asked for and put in the pane.
    pub agents: DbAgents,
}

impl Default for DbState {
    fn default() -> Self {
        Self {
            context: None,
            pointer: (0.0, 0.0),
            connections: Vec::new(),
            loaded: false,
            load_error: None,
            selected: String::new(),
            docs: Vec::new(),
            active: None,
            next_doc: 1,
            query_count: 0,
            request: 0,
            explore_request: 0,
            form_request: 0,
            database_catalogs: Vec::new(),
            selected_database: String::new(),
            database_by_connection: HashMap::new(),
            schemas: Vec::new(),
            schema: String::new(),
            tables: Vec::new(),
            explorer_more: false,
            exploring: false,
            explorer_error: None,
            filter: String::new(),
            expanded: Vec::new(),
            table_columns: HashMap::new(),
            menu: None,
            saved: Vec::new(),
            saved_error: None,
            history: Vec::new(),
            history_error: None,
            save_dialog: None,
            inspect: None,
            confirm: None,
            show_sql: true,
            query_editor_height: 220.0,
            form: ConnectionForm::default(),
            connection_dialog_open: false,
            editing_connection: false,
            busy: false,
            status: String::new(),
            status_error: String::new(),
            discovery_open: false,
            candidates: Vec::new(),
            demo: None,
            pane: PaneUi::default(),
            pick: Pick::default(),
            agents: DbAgents::default(),
        }
    }
}

impl DbState {
    /// The selected connection's record.
    pub fn connection(&self) -> Option<&Value> {
        self.connections
            .iter()
            .find(|c| c["id"].as_str() == Some(&self.selected))
    }

    /// A text field of the selected connection.
    pub fn connection_text(&self, key: &str) -> &str {
        self.connection()
            .and_then(|c| c[key].as_str())
            .unwrap_or_default()
    }

    /// The selected connection's engine.
    pub fn engine(&self) -> &str {
        self.connection_text("engine")
    }

    /// Whether the selected connection refuses writes.
    pub fn read_only(&self) -> bool {
        self.connection()
            .and_then(|c| c["readOnly"].as_bool())
            .unwrap_or(false)
    }

    /// The document on screen.
    pub fn active_doc(&self) -> Option<&Doc> {
        let id = self.active?;
        self.docs.iter().find(|d| d.id == id)
    }

    /// The document on screen, for changing.
    pub fn active_doc_mut(&mut self) -> Option<&mut Doc> {
        let id = self.active?;
        self.doc_mut(id)
    }

    /// A document by id.
    pub fn doc_mut(&mut self, id: u64) -> Option<&mut Doc> {
        self.docs.iter_mut().find(|d| d.id == id)
    }

    /// Hands out a request number.
    pub fn next_request(&mut self) -> u64 {
        self.request = self.request.wrapping_add(1);
        self.request
    }

    /// Sets the query editor height within the supported range.
    pub fn resize_query_editor(&mut self, height: f32) {
        if height.is_finite() {
            self.query_editor_height = height.clamp(90.0, 680.0);
        }
    }

    /// Opens a query document holding `text` and shows it.
    pub fn new_query(&mut self, text: &str) -> u64 {
        self.query_count = self.query_count.saturating_add(1);
        let doc = Doc::query(
            self.next_doc,
            &self.selected,
            &self.selected_database,
            self.query_count,
            text,
        );
        self.push_doc(doc)
    }

    fn push_doc(&mut self, doc: Doc) -> u64 {
        let id = doc.id;
        self.next_doc = self.next_doc.saturating_add(1);
        self.docs.push(doc);
        self.active = Some(id);
        id
    }

    /// Shows a table. A single click makes a preview tab the next table replaces. Returns the
    /// id of a document whose rows still have to be read.
    pub fn open_table(&mut self, table: &str, keep: bool) -> Option<u64> {
        let (schema, catalog) = (self.schema.clone(), self.selected_database.clone());
        if let Some(found) = self
            .docs
            .iter_mut()
            .find(|d| d.is_table(&schema, table, &catalog))
        {
            found.keep |= keep;
            self.active = Some(found.id);
            return None;
        }
        let id = self.next_doc;
        let mut doc = Doc::table(id, &self.selected, &catalog, &schema, table);
        doc.keep = keep;
        let preview = self
            .docs
            .iter()
            .position(|d| matches!(d.kind, DocKind::Table { .. }) && !d.keep);
        match preview {
            Some(at) => {
                self.next_doc = self.next_doc.saturating_add(1);
                self.docs[at] = doc;
                self.active = Some(id);
            }
            None => {
                self.push_doc(doc);
            }
        }
        Some(id)
    }

    /// Closes a document without asking; callers ask first when it holds changes.
    pub fn close_doc(&mut self, id: u64) {
        let Some(index) = self.docs.iter().position(|d| d.id == id) else {
            return;
        };
        self.docs.remove(index);
        if self.active == Some(id) {
            self.active = self
                .docs
                .get(index)
                .or_else(|| self.docs.last())
                .map(|d| d.id);
        }
    }

    /// Forgets everything read for the connection; tabs belong to one connection.
    pub fn reset_workspace(&mut self) {
        self.docs.clear();
        self.active = None;
        self.query_count = 0;
        self.database_catalogs.clear();
        self.selected_database.clear();
        self.saved.clear();
        self.history.clear();
        self.menu = None;
        self.context = None;
        self.save_dialog = None;
        self.reset_explorer();
    }

    /// Forgets the schemas and tables.
    pub fn reset_explorer(&mut self) {
        self.schemas.clear();
        self.schema.clear();
        self.tables.clear();
        self.explorer_more = false;
        self.filter.clear();
        self.expanded.clear();
        self.table_columns.clear();
        self.explorer_error = None;
        self.exploring = false;
    }
}
