//! The per-project choice to run the project's own TypeScript. It is kept in the app's data folder, so nothing inside the repository can switch it on,
//! and it holds the digest of the tsserver files the person approved: a changed file asks again.

use serde_json::{json, Map, Value};
use sha2::{Digest, Sha256};
use std::collections::HashMap;
use std::fs;
use std::io;
use std::path::{Path, PathBuf};
use std::sync::{Mutex, OnceLock};
use std::time::{Duration, SystemTime};

use crate::servers::tsserver_of;

/// What tsserver.js loads: the files that hold the compiler and the package description.
const IMPLEMENTATION_FILES: [&str; 4] =
    ["_tsserver.js", "typescript.js", "tsc.js", "../package.json"];
/// A file written this recently could change again without a new stamp, so it is hashed every time.
const SETTLE: Duration = Duration::from_secs(2);

struct CachedDigest {
    stamp: String,
    sha256: String,
}

fn digests() -> &'static Mutex<HashMap<PathBuf, CachedDigest>> {
    static DIGESTS: OnceLock<Mutex<HashMap<PathBuf, CachedDigest>>> = OnceLock::new();
    DIGESTS.get_or_init(|| Mutex::new(HashMap::new()))
}

fn stamp_of(path: &Path) -> io::Result<(String, bool)> {
    let meta = fs::metadata(path)?;
    let modified = meta.modified()?;
    let settled = SystemTime::now()
        .duration_since(modified)
        .is_ok_and(|age| age > SETTLE);
    let stamp = format!("{}:{:?}", meta.len(), modified);
    Ok((stamp, settled))
}

/// The SHA-256 of the tsserver file and the files it loads, or None when one cannot be read.
pub fn digest_of(path: &Path) -> Option<String> {
    let dir = path.parent()?;
    let mut files = vec![path.to_path_buf()];
    files.extend(
        IMPLEMENTATION_FILES
            .iter()
            .map(|name| dir.join(name))
            .filter(|file| file.exists()),
    );
    let mut stamp = String::new();
    let mut settled = true;
    for file in &files {
        let (part, ok) = stamp_of(file).ok()?;
        stamp.push_str(&format!("{}|{part}|", file.display()));
        settled &= ok;
    }
    if let Ok(cache) = digests().lock() {
        if settled {
            if let Some(known) = cache.get(path) {
                if known.stamp == stamp {
                    return Some(known.sha256.clone());
                }
            }
        }
    }
    let mut hasher = Sha256::new();
    for file in &files {
        let name = file.file_name()?.to_string_lossy().into_owned();
        hasher.update(name.as_bytes());
        hasher.update(fs::read(file).ok()?);
    }
    let sha256: String = hasher
        .finalize()
        .iter()
        .map(|byte| format!("{byte:02x}"))
        .collect();
    if let Ok(mut cache) = digests().lock() {
        if settled {
            cache.insert(
                path.to_path_buf(),
                CachedDigest {
                    stamp,
                    sha256: sha256.clone(),
                },
            );
        } else {
            cache.remove(path);
        }
    }
    Some(sha256)
}

/// The approvals file: one entry per project folder, holding the approved tsserver path and its digest.
pub struct WorkspaceTypescript {
    file: PathBuf,
}

impl WorkspaceTypescript {
    /// Keeps the approvals in `file`, which lives in the app's data folder.
    pub fn new(file: impl Into<PathBuf>) -> WorkspaceTypescript {
        WorkspaceTypescript { file: file.into() }
    }

    fn read(&self) -> Map<String, Value> {
        let Ok(text) = fs::read_to_string(&self.file) else {
            return Map::new();
        };
        match serde_json::from_str::<Value>(&text) {
            Ok(Value::Object(map)) => map
                .into_iter()
                .filter(|(_, value)| is_approval(value))
                .collect(),
            _ => Map::new(),
        }
    }

    fn write(&self, next: &Map<String, Value>) -> io::Result<()> {
        if let Some(parent) = self.file.parent() {
            fs::create_dir_all(parent)?;
        }
        let text = serde_json::to_string_pretty(next).map_err(io::Error::other)?;
        let mut temporary = self.file.clone();
        let name = self
            .file
            .file_name()
            .and_then(|name| name.to_str())
            .ok_or_else(|| io::Error::other("The TypeScript approval file has no valid name."))?;
        temporary.set_file_name(format!(".{name}.{}.tmp", std::process::id()));
        let mut file = fs::OpenOptions::new()
            .write(true)
            .create_new(true)
            .open(&temporary)?;
        use std::io::Write;
        if let Err(error) = file
            .write_all(text.as_bytes())
            .and_then(|_| file.sync_all())
        {
            return Err(cleanup_temporary(&temporary, error));
        }
        drop(file);
        if let Err(error) = fs::rename(&temporary, &self.file) {
            return Err(cleanup_temporary(&temporary, error));
        }
        Ok(())
    }

    /// The project's own tsserver, when it has one.
    pub fn candidate(&self, folder: &Path) -> Option<PathBuf> {
        let own = tsserver_of(folder);
        own.exists().then_some(own)
    }

    /// True only when the person approved exactly this tsserver for this project and its files are what they approved.
    pub fn approved(&self, folder: &Path, tsserver: &Path) -> bool {
        let key = folder.to_string_lossy().into_owned();
        let Some(entry) = self.read().get(&key).cloned() else {
            return false;
        };
        let path_matches =
            entry.get("path").and_then(Value::as_str) == Some(tsserver.to_string_lossy().as_ref());
        let approved_digest = entry
            .get("sha256")
            .and_then(Value::as_str)
            .unwrap_or_default();
        path_matches && tsserver.exists() && digest_of(tsserver).as_deref() == Some(approved_digest)
    }

    /// Approves the project's own tsserver as it is now. Returns the approved path, or None when the project has none.
    pub fn approve(&self, folder: &Path) -> io::Result<Option<PathBuf>> {
        let Some(own) = self.candidate(folder) else {
            return Ok(None);
        };
        let digest = digest_of(&own).ok_or_else(|| {
            io::Error::other("Could not verify the project's TypeScript server files.")
        })?;
        let mut next = self.read();
        next.insert(
            folder.to_string_lossy().into_owned(),
            json!({ "path": own.to_string_lossy(), "sha256": digest }),
        );
        self.write(&next)?;
        Ok(Some(own))
    }

    /// Forgets the approval for a project folder.
    pub fn revoke(&self, folder: &Path) -> io::Result<()> {
        let mut next = self.read();
        next.remove(folder.to_string_lossy().as_ref());
        self.write(&next)
    }
}

fn cleanup_temporary(path: &Path, cause: io::Error) -> io::Error {
    match fs::remove_file(path) {
        Ok(()) => cause,
        Err(cleanup) => io::Error::new(
            cause.kind(),
            format!(
                "Could not save the TypeScript approval file: {cause}. The temporary file could not be removed: {cleanup}."
            ),
        ),
    }
}

fn is_approval(value: &Value) -> bool {
    value.get("path").and_then(Value::as_str).is_some()
        && value
            .get("sha256")
            .and_then(Value::as_str)
            .is_some_and(|digest| !digest.is_empty())
}
