//! Recent statement history with duplicate removal, caps, and explicit flushing.
use crate::connection_store::{write_atomic, SecretStore};
use serde_json::{json, Value};
use std::{fs, path::PathBuf, sync::Mutex};

/// Maximum retained query history items.
pub const HISTORY_LIMIT: usize = 100;
/// Maximum SQL length retained in history.
pub const HISTORY_SQL_CHARS: usize = 10 * 1024;
/// Recent query history row.
#[derive(Clone, Debug, PartialEq)]
pub struct HistoryEntry {
    pub connection_id: String,
    pub sql: String,
    pub at: i64,
    pub ms: u64,
    pub rows: usize,
    pub error: Option<String>,
}
impl HistoryEntry {
    /// Creates an entry without an error.
    pub fn new(connection_id: &str, sql: impl Into<String>, at: i64, ms: u64, rows: usize) -> Self {
        Self {
            connection_id: connection_id.into(),
            sql: sql.into(),
            at,
            ms,
            rows,
            error: None,
        }
    }
}
/// Synchronous history store; call `flush` at application shutdown or after a batch.
pub struct QueryHistory {
    file: PathBuf,
    entries: Mutex<Vec<HistoryEntry>>,
    loaded: Mutex<bool>,
    secrets: Option<Box<dyn SecretStore + Send + Sync>>,
}
impl QueryHistory {
    /// Opens or creates history at the caller-provided path.
    pub fn new(file: PathBuf, _cipher: Option<()>) -> Self {
        Self {
            file,
            entries: Mutex::new(Vec::new()),
            loaded: Mutex::new(false),
            secrets: None,
        }
    }
    /// Creates history encrypted through the caller-provided secret store.
    pub fn encrypted<S: SecretStore + Send + Sync + 'static>(file: PathBuf, secrets: S) -> Self {
        Self {
            file,
            entries: Mutex::new(Vec::new()),
            loaded: Mutex::new(false),
            secrets: Some(Box::new(secrets)),
        }
    }
    fn ensure_loaded(&self, entries: &mut Vec<HistoryEntry>) -> Result<(), String> {
        let mut loaded = self
            .loaded
            .lock()
            .map_err(|_| "Query history is unavailable.".to_owned())?;
        if !*loaded {
            *entries = load(&self.file, self.secrets.as_deref())?;
            *loaded = true;
        }
        Ok(())
    }
    /// Returns history for one connection.
    pub fn list(&self, id: &str) -> Result<Vec<HistoryEntry>, String> {
        let mut entries = self
            .entries
            .lock()
            .map_err(|_| "Query history is unavailable.".to_owned())?;
        self.ensure_loaded(&mut entries)?;
        Ok(entries
            .iter()
            .filter(|e| e.connection_id == id)
            .cloned()
            .collect())
    }
    /// Adds or moves a statement to the front, truncating it at the Dawsha 1 cap.
    pub fn add(&self, mut entry: HistoryEntry) -> Result<(), String> {
        entry.sql = entry.sql.chars().take(HISTORY_SQL_CHARS).collect();
        let mut entries = self
            .entries
            .lock()
            .map_err(|_| "Query history is unavailable.".to_owned())?;
        self.ensure_loaded(&mut entries)?;
        entries.retain(|e| e.connection_id != entry.connection_id || e.sql != entry.sql);
        entries.insert(0, entry);
        entries.truncate(HISTORY_LIMIT);
        Ok(())
    }
    /// Removes entries for a deleted connection.
    pub fn forget(&self, id: &str) -> Result<(), String> {
        let mut entries = self
            .entries
            .lock()
            .map_err(|_| "Query history is unavailable.".to_owned())?;
        self.ensure_loaded(&mut entries)?;
        entries.retain(|e| e.connection_id != id);
        Ok(())
    }
    /// Clears all history or just one connection.
    pub fn clear(&self, id: Option<&str>) -> Result<(), String> {
        let mut entries = self
            .entries
            .lock()
            .map_err(|_| "Query history is unavailable.".to_owned())?;
        if id.is_none() {
            self.ensure_loaded(&mut entries)?;
            entries.clear();
        } else {
            self.ensure_loaded(&mut entries)?;
            entries.retain(|e| Some(e.connection_id.as_str()) != id);
        }
        Ok(())
    }
    /// Atomically writes the current history file.
    pub fn flush(&self) -> Result<(), String> {
        let entries = self
            .entries
            .lock()
            .map_err(|_| "Query history is unavailable.".to_owned())?;
        if !*self
            .loaded
            .lock()
            .map_err(|_| "Query history is unavailable.".to_owned())?
        {
            return Ok(());
        }
        let values: Vec<_> = entries.iter().map(to_value).collect();
        let body = if let Some(secrets) = self.secrets.as_deref() {
            let plain = json!({"entries":values}).to_string();
            json!({"version":2,"secret":secrets.seal(&plain).map_err(|_| "Query history could not be saved securely.".to_owned())?})
        } else {
            json!({"version":1,"entries":values})
        };
        write_atomic(&self.file, &body)
    }
}
fn to_value(e: &HistoryEntry) -> Value {
    let mut v =
        json!({"connectionId":e.connection_id,"sql":e.sql,"at":e.at,"ms":e.ms,"rows":e.rows});
    if let Some(error) = &e.error {
        v["error"] = json!(error);
    }
    v
}
fn load(
    file: &PathBuf,
    secrets: Option<&(dyn SecretStore + Send + Sync)>,
) -> Result<Vec<HistoryEntry>, String> {
    let text = match fs::read_to_string(file) {
        Ok(text) => text,
        Err(error) if error.kind() == std::io::ErrorKind::NotFound => return Ok(Vec::new()),
        Err(_) => {
            return Err(format!(
                "Query history could not be read: {}.",
                file.display()
            ))
        }
    };
    let value = serde_json::from_str::<Value>(&text).map_err(|_| {
        format!(
            "Query history has invalid JSON and was left untouched: {}.",
            file.display()
        )
    })?;
    let decoded = match (value.get("secret").and_then(Value::as_str), secrets) {
        (Some(secret), Some(store)) => match store.open(secret).and_then(|plain| {
            serde_json::from_str::<Value>(&plain)
                .map_err(|_| "History data could not be read.".to_owned())
        }) {
            Ok(value) => value,
            Err(_) => {
                return Err(format!(
                    "Query history could not be unlocked: {}.",
                    file.display()
                ))
            }
        },
        _ => value,
    };
    let rows = decoded
        .get("entries")
        .and_then(Value::as_array)
        .ok_or_else(|| {
            format!(
                "Query history has an invalid shape and was left untouched: {}.",
                file.display()
            )
        })?;
    Ok(rows
        .iter()
        .filter_map(|e| {
            Some(HistoryEntry {
                connection_id: e.get("connectionId")?.as_str()?.into(),
                sql: e
                    .get("sql")?
                    .as_str()?
                    .chars()
                    .take(HISTORY_SQL_CHARS)
                    .collect(),
                at: e.get("at").and_then(Value::as_i64).unwrap_or_default(),
                ms: e.get("ms").and_then(Value::as_u64).unwrap_or_default(),
                rows: usize::try_from(e.get("rows").and_then(Value::as_u64).unwrap_or_default())
                    .unwrap_or_default(),
                error: e.get("error").and_then(Value::as_str).map(str::to_owned),
            })
        })
        .take(HISTORY_LIMIT)
        .collect())
}
