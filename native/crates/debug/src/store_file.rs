//! Small JSON files under the app's data folder: read leniently, written atomically (temp file, then rename).

use std::fs;
use std::io::{self, Write};
use std::path::{Path, PathBuf};

use dawsha_services::run_paths::plain_path;
use serde_json::Value;

/// Reads a JSON file; a missing or damaged file is `None`.
pub fn read_json(path: &Path) -> Option<Value> {
    serde_json::from_str(&fs::read_to_string(path).ok()?).ok()
}

/// Writes `text` to `path` through `path.tmp`, creating the folder first.
pub fn write_atomic(path: &Path, text: &str) -> io::Result<()> {
    if let Some(dir) = path.parent() {
        fs::create_dir_all(dir)?;
    }
    let temp = PathBuf::from(format!("{}.tmp", path.display()));
    // On disk before the rename: a power cut must not leave an empty file under the real name.
    let mut file = fs::File::create(&temp)?;
    file.write_all(text.as_bytes())?;
    file.sync_all()?;
    drop(file);
    fs::rename(&temp, path)
}

/// The key a checkout is stored under: its canonical path, lower-cased on Windows.
pub fn folder_key(folder: &str) -> String {
    let real = fs::canonicalize(folder)
        .map(plain_path)
        .map(|path| path.to_string_lossy().to_string())
        .unwrap_or_else(|_| folder.to_string());
    if cfg!(windows) {
        real.to_lowercase()
    } else {
        real
    }
}
