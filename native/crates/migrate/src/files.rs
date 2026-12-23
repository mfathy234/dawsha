//! Bounded reads that never follow a link, atomic writes and checksums.

use serde_json::Value;
use sha2::{Digest, Sha256};
use std::fs;
use std::io::{ErrorKind, Write};
use std::path::{Component, Path, PathBuf};

pub(crate) const JSON_MAX: u64 = 8 * 1024 * 1024;
pub(crate) const HISTORY_FILE_MAX: u64 = 16 * 1024 * 1024;
pub(crate) const DATABASE_MAX: u64 = 256 * 1024 * 1024;

/// The bytes of a plain file, `None` when it is not there, or a sentence saying why it was not read.
pub(crate) fn read(path: &Path, max: u64) -> Result<Option<Vec<u8>>, String> {
    let name = path
        .file_name()
        .unwrap_or_default()
        .to_string_lossy()
        .into_owned();
    let found = match fs::symlink_metadata(path) {
        Ok(found) => found,
        Err(e) if e.kind() == ErrorKind::NotFound => return Ok(None),
        Err(_) => return Err(format!("{name} could not be read.")),
    };
    if !found.is_file() {
        return Err(format!("{name} is not a plain file."));
    }
    if found.len() > max {
        return Err(format!("{name} is too large."));
    }
    fs::read(path)
        .map(Some)
        .map_err(|_| format!("{name} could not be read."))
}

pub(crate) fn parse(bytes: &[u8], name: &str) -> Result<Value, String> {
    serde_json::from_slice(bytes).map_err(|_| format!("{name} is damaged."))
}

/// The plain files and folders directly inside `folder`, by name. Links are left alone.
pub(crate) fn entries(folder: &Path) -> Vec<(String, bool)> {
    let mut found: Vec<(String, bool)> = fs::read_dir(folder)
        .into_iter()
        .flatten()
        .filter_map(Result::ok)
        .filter_map(|entry| {
            let kind = entry.file_type().ok()?;
            let name = entry.file_name().into_string().ok()?;
            (!kind.is_symlink()).then_some((name, kind.is_dir()))
        })
        .collect();
    found.sort();
    found
}

/// A relative path made of plain names only.
pub(crate) fn plain(rel: &str) -> Result<PathBuf, String> {
    let path = PathBuf::from(rel);
    let ok = !rel.is_empty()
        && path
            .components()
            .all(|part| matches!(part, Component::Normal(_)));
    if ok {
        Ok(path)
    } else {
        Err(format!("{rel} is not a file of this folder."))
    }
}

/// Writes through a temporary sibling and a rename, so the file is either the old one or the new one.
pub(crate) fn write(path: &Path, bytes: &[u8]) -> Result<(), String> {
    let failed = || format!("{} could not be written.", path.display());
    let parent = path.parent().ok_or_else(failed)?;
    fs::create_dir_all(parent).map_err(|_| failed())?;
    let mut name = path.file_name().ok_or_else(failed)?.to_os_string();
    name.push(".import-tmp");
    let temporary = path.with_file_name(name);
    let result = fs::File::create(&temporary)
        .and_then(|mut file| {
            file.write_all(bytes)?;
            file.sync_all()
        })
        .and_then(|()| fs::rename(&temporary, path));
    if result.is_err() {
        let _ = fs::remove_file(&temporary);
    }
    result.map_err(|_| failed())
}

pub(crate) fn sha(bytes: &[u8]) -> String {
    format!("{:x}", Sha256::digest(bytes))
}

/// The checksum of a file, `None` when it is not there.
pub(crate) fn sha_of(path: &Path) -> Result<Option<String>, String> {
    match fs::read(path) {
        Ok(bytes) => Ok(Some(sha(&bytes))),
        Err(e) if e.kind() == ErrorKind::NotFound => Ok(None),
        Err(_) => Err(format!("{} could not be read.", path.display())),
    }
}
