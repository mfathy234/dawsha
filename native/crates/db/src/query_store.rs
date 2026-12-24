//! Saved SQL statements grouped by connection, with Dawsha 1 compatible limits.
use crate::connection_store::{write_atomic, SecretStore};
use serde_json::{json, Value};
use std::{
    fs,
    path::PathBuf,
    sync::atomic::{AtomicU64, Ordering},
};
static NEXT_ID: AtomicU64 = AtomicU64::new(1);

/// Maximum saved statements per connection.
pub const SAVED_PER_CONNECTION: usize = 100;
/// Maximum saved statements across the file.
pub const SAVED_TOTAL: usize = 1000;
/// Maximum query name length in Unicode scalar values.
pub const SAVED_NAME_CHARS: usize = 80;
/// Maximum query length in Unicode scalar values.
pub const SAVED_SQL_CHARS: usize = 50_000;
/// Saved query presented to the caller.
#[derive(Clone, Debug, PartialEq)]
pub struct SavedQuery {
    pub id: String,
    pub name: String,
    pub sql: String,
    pub at: i64,
}
/// Store that can encrypt saved SQL through an optional caller-supplied secret store.
pub struct SavedQueries<S = NoEncryption> {
    file: PathBuf,
    secrets: Option<S>,
}
/// Marker used by stores that leave saved SQL in the Dawsha 1 compatible plain file format.
pub struct NoEncryption;
impl SecretStore for NoEncryption {
    fn seal(&self, value: &str) -> Result<String, String> {
        Ok(value.into())
    }
    fn open(&self, value: &str) -> Result<String, String> {
        Ok(value.into())
    }
}
impl SavedQueries<NoEncryption> {
    /// Creates a plain saved-query store.
    pub fn new(file: PathBuf, _cipher: Option<()>) -> Self {
        Self {
            file,
            secrets: None,
        }
    }
}
impl<S: SecretStore> SavedQueries<S> {
    /// Creates an encrypted saved-query store.
    pub fn encrypted(file: PathBuf, secrets: S) -> Self {
        Self {
            file,
            secrets: Some(secrets),
        }
    }
}
impl<S: SecretStore> SavedQueries<S> {
    fn entries(&self) -> Result<Vec<Value>, String> {
        let text = match fs::read_to_string(&self.file) {
            Ok(text) => text,
            Err(e) if e.kind() == std::io::ErrorKind::NotFound => return Ok(Vec::new()),
            Err(_) => {
                return Err(
                    "The saved queries file could not be read, so it was left untouched.".into(),
                )
            }
        };
        let stored: Value = serde_json::from_str(&text).map_err(|_| {
            "The saved queries file could not be read, so it was left untouched.".to_owned()
        })?;
        let parsed = if let (Some(secret), Some(cipher)) = (
            stored.get("secret").and_then(Value::as_str),
            self.secrets.as_ref(),
        ) {
            let plain = cipher
                .open(secret)
                .map_err(|_| "The saved queries file could not be unlocked.".to_owned())?;
            serde_json::from_str(&plain)
                .map_err(|_| "The saved queries file could not be unlocked.".to_owned())?
        } else {
            stored
        };
        parsed
            .get("entries")
            .and_then(Value::as_array)
            .cloned()
            .ok_or_else(|| {
                format!(
                    "The saved queries file has an invalid shape and was left untouched: {}.",
                    self.file.display()
                )
            })
    }
    fn persist(&self, entries: &[Value]) -> Result<(), String> {
        let plain = json!({"entries":entries}).to_string();
        let body = if let Some(cipher) = self.secrets.as_ref() {
            json!({"version":2,"secret":cipher.seal(&plain).map_err(|_| "Dawsha could not save the query securely.".to_owned())?})
        } else {
            json!({"version":1,"entries":entries})
        };
        write_atomic(&self.file, &body)
            .map_err(|_| "Dawsha could not save the query to disk.".into())
    }
    /// Lists queries for one connection, sorted by name.
    pub fn list(&self, connection_id: &str) -> Result<Vec<SavedQuery>, String> {
        let mut out: Vec<_> = self
            .entries()?
            .iter()
            .filter(|e| e.get("connectionId").and_then(Value::as_str) == Some(connection_id))
            .filter_map(parse_query)
            .collect();
        out.sort_by(|a, b| {
            a.name
                .to_lowercase()
                .cmp(&b.name.to_lowercase())
                .then(a.name.cmp(&b.name))
        });
        Ok(out)
    }
    /// Adds a query or updates one by id after checking Dawsha 1's name and size rules.
    pub fn save(
        &self,
        connection_id: &str,
        name: &str,
        sql: &str,
        update_id: Option<&str>,
        at: i64,
    ) -> Result<SavedQuery, String> {
        let label = name.trim();
        if label.is_empty()
            || label.chars().count() > SAVED_NAME_CHARS
            || label.chars().any(|c| c == '\0' || c == '\n' || c == '\r')
        {
            return Err(format!(
                "Give the query a name of up to {SAVED_NAME_CHARS} characters."
            ));
        }
        if sql.trim().is_empty() || sql.contains('\0') {
            return Err("Write a statement to save.".into());
        }
        if sql.chars().count() > SAVED_SQL_CHARS {
            return Err("This statement is too long to save.".into());
        }
        if update_id.is_some_and(|id| {
            id.is_empty()
                || id.len() > 64
                || !id.chars().all(|c| c.is_ascii_alphanumeric() || c == '-')
        }) {
            return Err("This saved query no longer exists.".into());
        }
        let mut entries = self.entries()?;
        let mine: Vec<_> = entries
            .iter()
            .filter(|e| e.get("connectionId").and_then(Value::as_str) == Some(connection_id))
            .collect();
        if let Some(same) = mine.iter().find(|e| {
            e.get("name")
                .and_then(Value::as_str)
                .is_some_and(|n| n.eq_ignore_ascii_case(label))
                && e.get("id").and_then(Value::as_str) != update_id
        }) {
            return Err(format!(
                "A saved query named \"{}\" already exists on this connection.",
                same.get("name").and_then(Value::as_str).unwrap_or_default()
            ));
        }
        let target = update_id.and_then(|id| {
            mine.iter()
                .find(|e| e.get("id").and_then(Value::as_str) == Some(id))
                .map(|e| {
                    e.get("id")
                        .and_then(Value::as_str)
                        .unwrap_or_default()
                        .to_owned()
                })
        });
        if update_id.is_some() && target.is_none() {
            return Err("This saved query no longer exists.".into());
        }
        if target.is_none() && (mine.len() >= SAVED_PER_CONNECTION || entries.len() >= SAVED_TOTAL)
        {
            return Err(format!("A connection keeps up to {SAVED_PER_CONNECTION} saved queries. Delete one to make room."));
        }
        let id = target.unwrap_or_else(|| {
            format!(
                "q-{}-{}",
                std::process::id(),
                NEXT_ID.fetch_add(1, Ordering::Relaxed)
            )
        });
        let value = json!({"id":id,"connectionId":connection_id,"name":label,"sql":sql,"at":at});
        if let Some(index) = entries.iter().position(|e| {
            e.get("id").and_then(Value::as_str) == Some(&id)
                && e.get("connectionId").and_then(Value::as_str) == Some(connection_id)
        }) {
            entries[index] = value;
        } else {
            entries.push(value);
        }
        self.persist(&entries)?;
        Ok(SavedQuery {
            id,
            name: label.into(),
            sql: sql.into(),
            at,
        })
    }
    /// Removes a statement only when it belongs to the given connection.
    pub fn remove(&self, connection_id: &str, id: &str) -> Result<bool, String> {
        let mut entries = self.entries()?;
        let old = entries.len();
        entries.retain(|e| {
            !(e.get("connectionId").and_then(Value::as_str) == Some(connection_id)
                && e.get("id").and_then(Value::as_str) == Some(id))
        });
        if old == entries.len() {
            return Ok(false);
        }
        self.persist(&entries)?;
        Ok(true)
    }
    /// Renames one saved query after validating its connection scope and name rules.
    pub fn rename(
        &self,
        connection_id: &str,
        id: &str,
        name: &str,
        at: i64,
    ) -> Result<SavedQuery, String> {
        let label = name.trim();
        if label.is_empty()
            || label.chars().count() > SAVED_NAME_CHARS
            || label.chars().any(|c| c == '\0' || c == '\n' || c == '\r')
        {
            return Err(format!(
                "Give the query a name of up to {SAVED_NAME_CHARS} characters."
            ));
        }
        let mut entries = self.entries()?;
        let Some(target) = entries.iter().find(|entry| {
            entry.get("connectionId").and_then(Value::as_str) == Some(connection_id)
                && entry.get("id").and_then(Value::as_str) == Some(id)
        }) else {
            return Err("This saved query no longer exists.".into());
        };
        if let Some(other) = entries.iter().find(|entry| {
            entry.get("connectionId").and_then(Value::as_str) == Some(connection_id)
                && entry.get("id").and_then(Value::as_str) != Some(id)
                && entry
                    .get("name")
                    .and_then(Value::as_str)
                    .is_some_and(|value| value.eq_ignore_ascii_case(label))
        }) {
            return Err(format!(
                "A saved query named \"{}\" already exists on this connection.",
                other
                    .get("name")
                    .and_then(Value::as_str)
                    .unwrap_or_default()
            ));
        }
        let mut updated = target.clone();
        if let Some(map) = updated.as_object_mut() {
            map.insert("name".into(), json!(label));
            map.insert("at".into(), json!(at));
        }
        let Some(index) = entries.iter().position(|entry| {
            entry.get("connectionId").and_then(Value::as_str) == Some(connection_id)
                && entry.get("id").and_then(Value::as_str) == Some(id)
        }) else {
            return Err("This saved query no longer exists.".into());
        };
        entries[index] = updated;
        self.persist(&entries)?;
        parse_query(&entries[index]).ok_or_else(|| "The saved query could not be updated.".into())
    }
    /// Removes all saved statements for a removed connection.
    pub fn forget(&self, connection_id: &str) -> Result<(), String> {
        let mut entries = self.entries()?;
        entries.retain(|e| e.get("connectionId").and_then(Value::as_str) != Some(connection_id));
        self.persist(&entries)
    }
}
fn parse_query(value: &Value) -> Option<SavedQuery> {
    Some(SavedQuery {
        id: value.get("id")?.as_str()?.to_owned(),
        name: value.get("name")?.as_str()?.to_owned(),
        sql: value.get("sql")?.as_str()?.to_owned(),
        at: value.get("at")?.as_i64()?,
    })
}
