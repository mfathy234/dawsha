//! What agents added to the Orchestrator's inbox, kept in the app's own folder. A damaged file is set aside, never
//! overwritten.

use serde::{Deserialize, Serialize};
use std::path::{Path, PathBuf};
use std::sync::{Arc, Mutex, PoisonError};

/// The most items kept for one project.
pub const PROJECT_MAX: usize = 50;
/// The most items one session may add.
pub const SESSION_MAX: u32 = 10;
const ITEMS_MAX: usize = 1_000;
const FILE_MAX: u64 = 4 * 1024 * 1024;

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct Added {
    pub id: String,
    /// The project's folder.
    pub project: String,
    #[serde(default)]
    pub title: String,
    #[serde(default)]
    pub detail: String,
    /// A goal an agent wrote for a run that the person may start.
    #[serde(default)]
    pub draft: bool,
    #[serde(default)]
    pub at: i64,
}

#[derive(Debug, Default, Serialize, Deserialize)]
struct Saved {
    #[serde(default)]
    items: Vec<Added>,
}

/// Where the list is written, and the newest change that reached the disk.
#[derive(Debug, Clone, Default)]
pub struct File {
    path: Option<PathBuf>,
    written: Arc<Mutex<u64>>,
}

impl File {
    /// Reads the list at `path`. A file that cannot be read is kept under another name; when that fails too, nothing
    /// is ever written over it.
    pub fn open(path: PathBuf) -> (Self, Vec<Added>, Option<String>) {
        let (items, problem, keep) = match read(&path) {
            Ok(items) => (items, None, true),
            Err(()) => {
                let aside = path.with_extension("json.damaged");
                let kept = !aside.exists() && std::fs::rename(&path, &aside).is_ok();
                let why = "What agents added could not be read.".to_owned();
                (Vec::new(), Some(why), kept)
            }
        };
        let file = Self {
            path: keep.then_some(path),
            written: Arc::default(),
        };
        (file, items, problem)
    }

    /// Writes `items` as change number `change`, unless a later one is already there. Call it off the window's thread.
    pub fn write(&self, change: u64, items: Vec<Added>) -> Result<(), String> {
        let Some(path) = &self.path else {
            return Ok(());
        };
        let mut written = self.written.lock().unwrap_or_else(PoisonError::into_inner);
        if change <= *written {
            return Ok(());
        }
        let text = serde_json::to_string_pretty(&Saved { items }).map_err(|e| e.to_string())?;
        let temp = path.with_extension(format!("{}.tmp", std::process::id()));
        path.parent()
            .map_or(Ok(()), std::fs::create_dir_all)
            .and_then(|()| std::fs::write(&temp, text))
            .and_then(|()| std::fs::rename(&temp, path))
            .map_err(|error| format!("Could not save what agents added: {error}"))?;
        *written = change;
        Ok(())
    }
}

fn read(path: &Path) -> Result<Vec<Added>, ()> {
    let meta = match std::fs::metadata(path) {
        Ok(meta) => meta,
        Err(error) if error.kind() == std::io::ErrorKind::NotFound => return Ok(Vec::new()),
        Err(_) => return Err(()),
    };
    if meta.len() > FILE_MAX {
        return Err(());
    }
    let bytes = std::fs::read(path).map_err(|_| ())?;
    let saved: Saved = serde_json::from_slice(&bytes).map_err(|_| ())?;
    let safe = |id: &str| {
        !id.is_empty() && id.len() <= 64 && id.chars().all(|c| c.is_ascii_alphanumeric())
    };
    Ok(saved
        .items
        .into_iter()
        .filter(|item| safe(&item.id) && !item.project.is_empty())
        .take(ITEMS_MAX)
        .collect())
}
