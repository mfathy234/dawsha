//! Saves project files: an existing file is checked against the time it was read, and a deleted one is written again.

use crate::fsutil::{decode_text, mtime_ms};
use crate::paths::real_path;
use crate::read::{Unreadable, MAX_EDIT_BYTES};
use crate::resolve::{child_of, in_scope, resolve_project_file, under, MissingFile, ResolvedFile};
use std::fs::{File, OpenOptions};
use std::io::{Read, Seek, SeekFrom, Write};
use std::path::Path;

/// Why a save did not happen. `conflict` is set when the file changed on disk since it was read, so nothing was written.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct SaveError {
    pub conflict: bool,
    pub message: String,
}

impl SaveError {
    fn failed(message: impl Into<String>) -> Self {
        Self {
            conflict: false,
            message: message.into(),
        }
    }
}

/// Saves a file through one open handle, so the checks and the write see the same file. Returns the new modification time.
pub fn write_project_file(
    folder: &str,
    path: &str,
    text: &str,
    expected_mtime_ms: f64,
) -> Result<f64, SaveError> {
    if !expected_mtime_ms.is_finite() {
        return Err(SaveError::failed("Invalid save request."));
    }
    if u64::try_from(text.len()).unwrap_or(u64::MAX) > MAX_EDIT_BYTES {
        return Err(SaveError::failed("File is too large to save here."));
    }
    let target = match resolve_project_file(folder, path) {
        Ok(target) => target,
        Err(error) => {
            return match error.missing {
                Some(missing) => create_project_file(&missing, text),
                None => Err(SaveError::failed(error.message)),
            }
        }
    };
    let mut file = OpenOptions::new()
        .read(true)
        .write(true)
        .open(&target.full)
        .map_err(|error| SaveError::failed(format!("Could not open {}: {error}", target.rel)))?;
    save_open(&mut file, &target, text, expected_mtime_ms)
}

fn save_open(
    file: &mut File,
    target: &ResolvedFile,
    text: &str,
    expected_mtime_ms: f64,
) -> Result<f64, SaveError> {
    let rel = &target.rel;
    let info = file
        .metadata()
        .map_err(|error| SaveError::failed(format!("Could not save {rel}: {error}")))?;
    if !info.is_file() {
        return Err(SaveError::failed(format!("{rel} is not a file.")));
    }
    if info.len() > MAX_EDIT_BYTES {
        return Err(SaveError::failed(format!(
            "{rel} is too large to edit here."
        )));
    }
    let mut bytes = Vec::new();
    file.read_to_end(&mut bytes)
        .map_err(|error| SaveError::failed(format!("Could not save {rel}: {error}")))?;
    if let Err(reason) = decode_text(&bytes) {
        return Err(SaveError::failed(match reason {
            Unreadable::Binary => format!("{rel} is a binary file."),
            _ => format!(
                "{rel} is not UTF-8, so it cannot be saved here. Open it in an external editor."
            ),
        }));
    }
    if mtime_ms(&info) != expected_mtime_ms {
        return Err(SaveError {
            conflict: true,
            message: format!("{rel} changed on disk."),
        });
    }
    write_all_at_start(file, text)
        .map_err(|error| SaveError::failed(format!("Could not save {rel}: {error}")))?;
    file.metadata()
        .map(|after| mtime_ms(&after))
        .map_err(|error| SaveError::failed(format!("Could not save {rel}: {error}")))
}

fn write_all_at_start(file: &mut File, text: &str) -> std::io::Result<()> {
    file.set_len(0)?;
    file.seek(SeekFrom::Start(0))?;
    file.write_all(text.as_bytes())?;
    file.sync_all()
}

/// Writes a file that was deleted while it was open, as long as its folder is still inside the project.
fn create_project_file(missing: &MissingFile, text: &str) -> Result<f64, SaveError> {
    let outside = || SaveError::failed(format!("Path is outside the project: {}", missing.rel));
    let lexical = child_of(&missing.root, &missing.rel).ok_or_else(outside)?;
    let name = lexical.file_name().ok_or_else(outside)?;
    let parent = lexical.parent().and_then(real_path).ok_or_else(|| {
        SaveError::failed(format!(
            "Could not save {}: its folder does not exist.",
            missing.rel
        ))
    })?;
    let full = parent.join(name);
    let real_rel = under(&missing.real_root, &full).ok_or_else(outside)?;
    if real_rel.starts_with("..") || !in_scope(&missing.scope, &real_rel) {
        return Err(outside());
    }
    create_new(&full, text)
        .map_err(|error| SaveError::failed(format!("Could not save {}: {error}", missing.rel)))
}

fn create_new(full: &Path, text: &str) -> std::io::Result<f64> {
    let mut file = OpenOptions::new().write(true).create_new(true).open(full)?;
    file.write_all(text.as_bytes())?;
    file.sync_all()?;
    Ok(mtime_ms(&file.metadata()?))
}
