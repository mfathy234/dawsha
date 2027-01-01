//! Shared database models and result limits.
use serde_json::Value;

/// Supported database engine identifiers.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Engine {
    Postgres,
    SqlServer,
    Mysql,
    Sqlite,
    MongoDb,
    Redis,
}
/// SQL engines supported by editable statements.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum SqlEngine {
    Postgres,
    SqlServer,
    Mysql,
    Sqlite,
}
/// User-visible database cell value.
pub type DbCell = Value;
/// Maximum number of query result rows.
pub const MAX_RESULT_ROWS: usize = 1000;
/// Maximum number of database explorer nodes.
pub const MAX_NODE_ITEMS: usize = 500;
/// Maximum returned cell text length.
pub const MAX_CELL_CHARS: usize = 4096;

/// Query execution limits.
#[derive(Clone, Copy, Debug)]
pub struct RunOptions {
    pub max_rows: usize,
    pub timeout_ms: u64,
    pub read_only: bool,
}
/// Query result returned to the application.
#[derive(Clone, Debug, PartialEq)]
pub struct QueryResult {
    pub columns: Vec<String>,
    pub rows: Vec<Vec<DbCell>>,
    pub row_count: usize,
    pub truncated: bool,
    pub ms: u64,
    pub affected: Option<u64>,
    /// The one table the rows came from, when the engine can tell.
    pub origin: Option<Origin>,
}
/// Where the columns of a result came from.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Origin {
    /// The table's schema.
    pub schema: String,
    /// The table.
    pub table: String,
    /// Per result column, the table column behind it; `None` for a computed one.
    pub columns: Vec<Option<String>>,
}

impl Origin {
    /// The origin of columns given as `(schema, table, column)`, or `None` unless every
    /// column that came from a table came from the same one.
    pub fn of(columns: &[Option<(String, String, String)>]) -> Option<Self> {
        let mut found = columns.iter().flatten();
        let (schema, table, _) = found.next()?;
        if table.is_empty() || found.any(|(s, t, _)| s != schema || t != table) {
            return None;
        }
        let columns = columns
            .iter()
            .map(|column| {
                column
                    .as_ref()
                    .map(|(_, _, name)| name.clone())
                    .filter(|name| !name.is_empty())
            })
            .collect();
        Some(Self {
            schema: schema.clone(),
            table: table.clone(),
            columns,
        })
    }
}
/// Database table or view in an explorer listing.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct DbTable {
    pub name: String,
    pub kind: String,
}
/// Bounded table listing.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct DbTableList {
    pub tables: Vec<DbTable>,
    pub more: bool,
}
/// Column metadata in an explorer listing.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct DbColumn {
    pub name: String,
    pub kind: String,
    pub nullable: bool,
    pub primary: bool,
}

/// Common engine interface so non-SQLite drivers can be supplied independently later.
pub trait Driver {
    /// Runs SQL with result caps.
    fn query(&self, sql: &str, options: RunOptions) -> Result<QueryResult, String>;
    /// Returns a plan without running the query.
    fn explain(&self, sql: &str) -> Result<QueryResult, String>;
    /// Closes the underlying connection when supported.
    fn close(&self) -> Result<(), String>;
}
