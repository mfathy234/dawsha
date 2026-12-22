//! Shell command history per project, kept in `shell-history.json` so every checkout of a project shares one list.
use crate::atomic::write_atomic;
use serde_json::{json, Map, Value};
use std::collections::BTreeMap;
use std::io;
use std::path::{Path, PathBuf};
use std::sync::Mutex;

/// Newest commands kept per project.
pub const HISTORY_LIMIT: usize = 500;
const FILE_NAME: &str = "shell-history.json";
const MAX_COMMAND_UNITS: usize = 8000;
static HISTORY_LOCK: Mutex<()> = Mutex::new(());

/// One command the user ran in a shell, with the folder it ran in.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ShellHistoryEntry {
    /// The command text as typed.
    pub command: String,
    /// The working folder when the command ran.
    pub cwd: String,
    /// When the command was recorded, in epoch milliseconds.
    pub at: i64,
}

/// Whether `command` may be stored: not blank, at most 8000 UTF-16 units, and free of control characters other than tab, newline and carriage return.
pub fn valid_history_command(command: &str) -> bool {
    !command.trim().is_empty()
        && command.encode_utf16().count() <= MAX_COMMAND_UNITS
        && !command.chars().any(is_forbidden_control)
}

fn is_forbidden_control(character: char) -> bool {
    matches!(u32::from(character), 0x00..=0x08 | 0x0b..=0x1f | 0x7f)
}

/// The command history of every project, backed by one file in a folder.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ShellHistory {
    folder: PathBuf,
    path: PathBuf,
    entries: BTreeMap<String, Vec<ShellHistoryEntry>>,
    recovered: bool,
}

impl ShellHistory {
    /// Loads the history stored in `folder`, moving a damaged file aside before starting a new history.
    pub fn open(folder: &Path) -> io::Result<Self> {
        let path = folder.join(FILE_NAME);
        let (entries, recovered) = match std::fs::read(&path) {
            Ok(bytes) => match parse_entries(&bytes) {
                Ok(entries) => (entries, false),
                Err(_) => {
                    preserve_damaged(&path)?;
                    (BTreeMap::new(), true)
                }
            },
            Err(error) if error.kind() == io::ErrorKind::NotFound => (BTreeMap::new(), false),
            Err(error) => return Err(error),
        };
        Ok(Self {
            folder: folder.to_path_buf(),
            path,
            entries,
            recovered,
        })
    }

    /// The project's commands, newest first. Empty when the project has none.
    pub fn list(&self, project_id: &str) -> Vec<ShellHistoryEntry> {
        self.entries.get(project_id).cloned().unwrap_or_default()
    }

    /// Whether loading this history moved a damaged file aside.
    pub fn recovered(&self) -> bool {
        self.recovered
    }

    /// Puts a command at the top of the project's list, keeping the newest 500, and saves the file. Invalid commands are ignored.
    pub fn add(&mut self, project_id: &str, command: &str, cwd: &str, at: i64) -> io::Result<()> {
        if !valid_history_command(command) {
            return Ok(());
        }
        let _guard = HISTORY_LOCK.lock().map_err(|_| {
            io::Error::other("Shell history is unavailable because another save failed.")
        })?;
        self.entries = match std::fs::read(&self.path) {
            Ok(bytes) => match parse_entries(&bytes) {
                Ok(entries) => entries,
                Err(_) => {
                    preserve_damaged(&self.path)?;
                    self.recovered = true;
                    BTreeMap::new()
                }
            },
            Err(error) if error.kind() == io::ErrorKind::NotFound => BTreeMap::new(),
            Err(error) => return Err(error),
        };
        let newest = ShellHistoryEntry {
            command: command.to_string(),
            cwd: cwd.to_string(),
            at,
        };
        let mut list = vec![newest];
        list.extend(self.entries.get(project_id).into_iter().flatten().cloned());
        list.truncate(HISTORY_LIMIT);
        self.entries.insert(project_id.to_string(), list);
        self.save()
    }

    fn save(&self) -> io::Result<()> {
        std::fs::create_dir_all(&self.folder)?;
        write_atomic(&self.path, to_json(&self.entries).to_string().as_bytes())
    }
}

fn preserve_damaged(path: &Path) -> io::Result<()> {
    let millis = std::time::SystemTime::now()
        .duration_since(std::time::UNIX_EPOCH)
        .map_err(io::Error::other)?
        .as_millis();
    let mut suffix = 0_u32;
    loop {
        let name = if suffix == 0 {
            format!("shell-history.damaged-{millis}.json")
        } else {
            format!("shell-history.damaged-{millis}-{suffix}.json")
        };
        let backup = path.with_file_name(name);
        if backup.exists() {
            suffix = suffix.saturating_add(1);
            continue;
        }
        return std::fs::rename(path, backup);
    }
}

fn parse_entries(bytes: &[u8]) -> io::Result<BTreeMap<String, Vec<ShellHistoryEntry>>> {
    let value = serde_json::from_slice::<Value>(bytes).map_err(|_| {
        io::Error::new(io::ErrorKind::InvalidData, "Shell history file is damaged.")
    })?;
    let Value::Object(projects) = value else {
        return Err(io::Error::new(
            io::ErrorKind::InvalidData,
            "Shell history file is damaged.",
        ));
    };
    Ok(projects
        .iter()
        .filter_map(|(project, values)| {
            let list = values.as_array()?;
            Some((
                project.clone(),
                list.iter()
                    .filter_map(entry_from_json)
                    .take(HISTORY_LIMIT)
                    .collect(),
            ))
        })
        .collect())
}

fn entry_from_json(value: &Value) -> Option<ShellHistoryEntry> {
    let command = value.get("command")?.as_str()?;
    let cwd = value.get("cwd")?.as_str()?;
    let at = value.get("at")?.as_i64()?;
    valid_history_command(command).then(|| ShellHistoryEntry {
        command: command.to_string(),
        cwd: cwd.to_string(),
        at,
    })
}

fn to_json(entries: &BTreeMap<String, Vec<ShellHistoryEntry>>) -> Value {
    let projects: Map<String, Value> = entries
        .iter()
        .map(|(project, list)| {
            (
                project.clone(),
                Value::Array(list.iter().map(entry_to_json).collect()),
            )
        })
        .collect();
    Value::Object(projects)
}

fn entry_to_json(entry: &ShellHistoryEntry) -> Value {
    json!({"command": entry.command, "cwd": entry.cwd, "at": entry.at})
}
