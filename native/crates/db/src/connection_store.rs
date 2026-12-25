//! Saved connection metadata with secrets delegated to a caller-provided secure store.
use serde_json::{json, Value};
use std::{
    fs,
    path::{Path, PathBuf},
    sync::atomic::{AtomicU64, Ordering},
};

static IDS: AtomicU64 = AtomicU64::new(1);
const UNAVAILABLE: &str = "Secure OS credential storage is unavailable, so a password cannot be saved. Remove the password or enable the system keychain.";

/// Caller-owned encryption interface. Implementations must use secure credential storage.
pub trait SecretStore {
    fn seal(&self, value: &str) -> Result<String, String>;
    fn open(&self, value: &str) -> Result<String, String>;
}
/// File-backed store for Dawsha 1 compatible connection records.
pub struct ConnectionStore<S> {
    file: PathBuf,
    secrets: S,
}
impl<S: SecretStore> ConnectionStore<S> {
    /// Creates a store at an explicit data-folder path.
    pub fn new(file: PathBuf, secrets: S) -> Self {
        Self { file, secrets }
    }
    fn read(&self) -> Result<Vec<Value>, String> {
        match fs::read_to_string(&self.file) {
            Ok(text) => serde_json::from_str::<Value>(&text)
                .ok()
                .and_then(|data| data.get("connections").and_then(Value::as_array).cloned())
                .ok_or_else(|| {
                    format!(
                        "The saved connections file is damaged and was left untouched: {}.",
                        self.file.display()
                    )
                }),
            Err(error) if error.kind() == std::io::ErrorKind::NotFound => Ok(Vec::new()),
            Err(_) => Err(format!(
                "The saved connections file could not be read: {}.",
                self.file.display()
            )),
        }
    }
    /// Lists public connection fields without secret blobs.
    pub fn list(&self) -> Result<Vec<Value>, String> {
        Ok(self.read()?.iter().map(public_fields).collect())
    }
    /// Opens one connection secret through the supplied secret store.
    pub fn get(&self, id: &str) -> Result<Option<Value>, String> {
        let Some(record) = self
            .read()?
            .into_iter()
            .find(|item| item.get("id").and_then(Value::as_str) == Some(id))
        else {
            return Ok(None);
        };
        let mut out = public_fields(&record);
        if let Some(secret) = record.get("secret").and_then(Value::as_str) {
            let plain = self.secrets.open(secret).map_err(|_| "The saved password could not be unlocked. Edit the connection and enter it again.".to_owned())?;
            let opened: Value = serde_json::from_str(&plain).map_err(|_| "The saved password could not be unlocked. Edit the connection and enter it again.".to_owned())?;
            if let Some(map) = out.as_object_mut() {
                map.insert(
                    "password".into(),
                    opened.get("password").cloned().unwrap_or(json!("")),
                );
                map.insert(
                    "connectionString".into(),
                    opened.get("connectionString").cloned().unwrap_or(json!("")),
                );
            }
        }
        Ok(Some(out))
    }
    /// Saves a connection object, keeping password and connection string outside plaintext JSON.
    pub fn save(&self, input: &Value) -> Result<String, String> {
        let id = input
            .get("id")
            .and_then(Value::as_str)
            .filter(|s| !s.is_empty())
            .map(str::to_owned)
            .unwrap_or_else(new_id);
        let mut records = self.read()?;
        let name = input
            .get("name")
            .and_then(Value::as_str)
            .unwrap_or("")
            .trim();
        if name.is_empty() {
            return Err("Give the connection a name.".into());
        }
        if records.iter().any(|r| {
            r.get("id").and_then(Value::as_str) != Some(&id)
                && r.get("name")
                    .and_then(Value::as_str)
                    .is_some_and(|n| n.eq_ignore_ascii_case(name))
        }) {
            return Err("Use a unique connection name.".into());
        }
        let mut password = input
            .get("password")
            .and_then(Value::as_str)
            .unwrap_or("")
            .to_owned();
        let connection = input
            .get("connectionString")
            .and_then(Value::as_str)
            .unwrap_or("");
        if password.is_empty() && input.get("mode").and_then(Value::as_str) != Some("string") {
            if let Some(previous) = records
                .iter()
                .find(|r| r.get("id").and_then(Value::as_str) == Some(&id))
            {
                if let Some(sealed) = previous.get("secret").and_then(Value::as_str) {
                    let plain = self.secrets.open(sealed).map_err(|_| "The saved password could not be unlocked. Edit the connection and enter it again.".to_owned())?;
                    let old: Value = serde_json::from_str(&plain).map_err(|_| "The saved password could not be unlocked. Edit the connection and enter it again.".to_owned())?;
                    let old_password = old
                        .get("password")
                        .and_then(Value::as_str)
                        .unwrap_or("")
                        .to_owned();
                    let same = ["engine", "host", "port", "user"]
                        .iter()
                        .all(|key| previous.get(*key) == input.get(*key));
                    if !old_password.is_empty() && !same {
                        return Err("The saved password only works with the saved engine, host, port and user. Enter the password again.".into());
                    }
                    password = old_password;
                }
            }
        }
        let secret = if password.is_empty() && connection.is_empty() {
            None
        } else {
            Some(
                self.secrets
                    .seal(&json!({"password":password,"connectionString":connection}).to_string())
                    .map_err(|_| UNAVAILABLE.to_owned())?,
            )
        };
        let mut record = input.clone();
        if let Some(map) = record.as_object_mut() {
            map.remove("password");
            map.remove("connectionString");
            map.remove("address");
            map.insert("id".into(), json!(id));
            map.insert("name".into(), json!(name));
            match secret {
                Some(value) => {
                    map.insert("secret".into(), json!(value));
                }
                None => {
                    map.remove("secret");
                }
            }
        }
        if let Some(at) = records
            .iter()
            .position(|r| r.get("id").and_then(Value::as_str) == Some(&id))
        {
            records[at] = record;
        } else {
            if records.len() >= 50 {
                return Err("You can save up to 50 connections.".into());
            }
            records.push(record);
        }
        write_atomic(&self.file, &json!({"version":1,"connections":records}))?;
        Ok(id)
    }
    /// Removes a saved connection by id.
    pub fn remove(&self, id: &str) -> Result<bool, String> {
        let mut rows = self.read()?;
        let before = rows.len();
        rows.retain(|r| r.get("id").and_then(Value::as_str) != Some(id));
        if rows.len() == before {
            return Ok(false);
        }
        write_atomic(&self.file, &json!({"version":1,"connections":rows}))?;
        Ok(true)
    }
}
fn public_fields(record: &Value) -> Value {
    let mut out = record.clone();
    if let Some(map) = out.as_object_mut() {
        map.remove("secret");
        let address = if record.get("engine").and_then(Value::as_str) == Some("sqlite") {
            record
                .get("file")
                .and_then(Value::as_str)
                .unwrap_or("")
                .to_owned()
        } else {
            format!(
                "{}:{}",
                record.get("host").and_then(Value::as_str).unwrap_or(""),
                record
                    .get("port")
                    .and_then(Value::as_u64)
                    .unwrap_or_default()
            )
        };
        map.insert("address".into(), json!(address));
    }
    out
}
fn new_id() -> String {
    // The time keeps an id from coming back after a restart, when something may still be saved under it.
    let millis = std::time::SystemTime::now()
        .duration_since(std::time::UNIX_EPOCH)
        .map_or(0, |since| since.as_millis());
    format!(
        "db-{millis}-{}-{}",
        std::process::id(),
        IDS.fetch_add(1, Ordering::Relaxed)
    )
}
pub(crate) fn write_atomic(file: &Path, value: &Value) -> Result<(), String> {
    let parent = file
        .parent()
        .ok_or_else(|| "The data folder path is invalid.".to_owned())?;
    fs::create_dir_all(parent)
        .map_err(|_| "The database data folder could not be created.".to_owned())?;
    let temp = file.with_extension(format!(
        "{}-{}.tmp",
        std::process::id(),
        IDS.fetch_add(1, Ordering::Relaxed)
    ));
    fs::write(
        &temp,
        serde_json::to_vec_pretty(value)
            .map_err(|_| "The database data could not be encoded.".to_owned())?,
    )
    .map_err(|_| "The database data could not be written.".to_owned())?;
    fs::rename(&temp, file).map_err(|_| {
        let _ = fs::remove_file(temp);
        "The database data could not be saved.".to_owned()
    })
}
