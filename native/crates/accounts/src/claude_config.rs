//! Snapshot and compare-before-save for Claude Code's config file, so a write never silently drops a change Claude made meanwhile.

use std::fs;
use std::path::{Path, PathBuf};
use std::time::SystemTime;

/// Files larger than this are not read as a config.
pub const MAX_CONFIG_BYTES: u64 = 20 * 1024 * 1024;
/// Suffix of the copy kept beside the config before it is replaced.
pub const BACKUP_SUFFIX: &str = ".dawsha-bak";
/// Suffix of the temporary file the new text is written to before the rename.
pub const TEMP_SUFFIX: &str = ".dawsha-tmp";

const CHANGED_WHILE_SAVING: &str =
    "The file changed while Dawsha was saving. Nothing was written; try again.";
const SAVE_FAILED: &str = "The file could not be saved. Nothing was changed.";

/// The text of a file and the stamp used to notice that it changed before saving.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct ConfigSnapshot {
    /// The file's text as it was read.
    pub text: String,
    modified: SystemTime,
    len: u64,
}

/// Reads a file with its stamp; None when it does not exist, is not a file, is too large, or cannot be read.
pub fn read_snapshot(path: &Path) -> Option<ConfigSnapshot> {
    let meta = fs::metadata(path).ok()?;
    if !meta.is_file() || meta.len() > MAX_CONFIG_BYTES {
        return None;
    }
    let text = fs::read_to_string(path).ok()?;
    Some(ConfigSnapshot {
        text,
        modified: meta.modified().unwrap_or(SystemTime::UNIX_EPOCH),
        len: meta.len(),
    })
}

/// Replaces the file with `text`, provided it still matches `before`. The previous file is copied to `<file>.dawsha-bak`,
/// the new text goes to a temporary file beside it and is renamed over it. A symlink is followed so the link stays,
/// and the file keeps its permissions. Refuses when the file changed since `before` was read, because Claude Code may be writing it too.
pub fn save_atomically(path: &Path, text: &str, before: &ConfigSnapshot) -> Result<(), String> {
    let target = fs::canonicalize(path).map_err(|_| SAVE_FAILED.to_string())?;
    let temp = PathBuf::from(format!("{}{TEMP_SUFFIX}", target.display()));
    let result = write_and_swap(&target, &temp, text, before);
    if result.is_err() {
        let _ = fs::remove_file(&temp);
    }
    result
}

fn write_and_swap(
    target: &Path,
    temp: &Path,
    text: &str,
    before: &ConfigSnapshot,
) -> Result<(), String> {
    let permissions = fs::metadata(target)
        .map_err(|_| SAVE_FAILED.to_string())?
        .permissions();
    fs::write(temp, text).map_err(|_| SAVE_FAILED.to_string())?;
    fs::set_permissions(temp, permissions).map_err(|_| SAVE_FAILED.to_string())?;
    if !matches_snapshot(target, before)? {
        return Err(CHANGED_WHILE_SAVING.to_string());
    }
    let backup = PathBuf::from(format!("{}{BACKUP_SUFFIX}", target.display()));
    fs::copy(target, &backup).map_err(|_| SAVE_FAILED.to_string())?;
    fs::rename(temp, target).map_err(|_| SAVE_FAILED.to_string())
}

fn matches_snapshot(target: &Path, before: &ConfigSnapshot) -> Result<bool, String> {
    let now = fs::metadata(target).map_err(|_| SAVE_FAILED.to_string())?;
    let modified = now.modified().unwrap_or(SystemTime::UNIX_EPOCH);
    Ok(modified == before.modified && now.len() == before.len)
}
