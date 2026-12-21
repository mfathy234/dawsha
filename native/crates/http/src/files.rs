//! Safe JSON file operations and Electron-compatible workspace slugs.

use serde_json::Value;
use sha2::{Digest, Sha256};
use std::fs;
use std::io::Write;
use std::path::{Component, Path, PathBuf};
use unicode_normalization::UnicodeNormalization;

/// Creates the Electron-compatible normalized label and ten-character id hash.
pub fn slug(name: &str, id: &str) -> String {
    let mut label = String::new();
    let mut separator = false;
    for ch in name.nfkd().flat_map(char::to_lowercase) {
        if ch.is_ascii_alphanumeric() || ch == '_' || ch == '-' {
            if separator && !label.is_empty() {
                label.push('-');
            }
            separator = false;
            if label.chars().count() < 60 {
                label.push(ch);
            }
        } else {
            separator = true;
        }
    }
    let label = label.trim_matches('-');
    let label = if label.is_empty() { "item" } else { label };
    let hash = Sha256::digest(id.as_bytes());
    let encoded = format!("{hash:x}");
    format!("{label}-{}", &encoded[..10])
}

/// Tests whether a path is a strict descendant of a root directory.
pub fn within(root: &Path, path: &Path) -> bool {
    path.strip_prefix(root).is_ok_and(|relative| {
        !relative.as_os_str().is_empty()
            && !relative
                .components()
                .any(|part| matches!(part, Component::ParentDir))
    })
}

/// Reads JSON, returning the fallback only when the file does not exist.
pub fn read_json<T: serde::de::DeserializeOwned>(path: &Path, fallback: T) -> Result<T, String> {
    match fs::read(path) {
        Ok(bytes) => serde_json::from_slice(&bytes)
            .map_err(|_| "The HTTP workspace JSON file is invalid.".into()),
        Err(error) if error.kind() == std::io::ErrorKind::NotFound => Ok(fallback),
        Err(_) => Err("The HTTP workspace file could not be read.".into()),
    }
}

/// Writes formatted JSON through a temporary file and rename.
pub fn atomic_json(path: &Path, value: &Value) -> Result<(), String> {
    let parent = path
        .parent()
        .ok_or_else(|| "The HTTP storage path has no parent folder.".to_owned())?;
    fs::create_dir_all(parent)
        .map_err(|_| "The HTTP storage folder could not be created.".to_owned())?;
    let suffix = format!(
        "{}.{}.tmp",
        std::process::id(),
        TEMP_SEQUENCE.fetch_add(1, std::sync::atomic::Ordering::Relaxed)
    );
    let name = path
        .file_name()
        .ok_or_else(|| "The HTTP storage path has no file name.".to_owned())?
        .to_string_lossy();
    let temporary: PathBuf = parent.join(format!(".{name}.{suffix}"));
    let data = serde_json::to_vec_pretty(value)
        .map_err(|_| "The HTTP data could not be encoded as JSON.".to_owned())?;
    let mut file = fs::OpenOptions::new()
        .write(true)
        .create_new(true)
        .open(&temporary)
        .map_err(|_| "The temporary HTTP file could not be created.".to_owned())?;
    let result = file.write_all(&data).and_then(|()| file.sync_all());
    drop(file);
    if result.is_err() {
        let _ = fs::remove_file(&temporary);
        return Err("The HTTP file could not be written.".into());
    }
    fs::rename(&temporary, path).map_err(|_| {
        let _ = fs::remove_file(&temporary);
        "The HTTP file could not be replaced.".to_owned()
    })
}

static TEMP_SEQUENCE: std::sync::atomic::AtomicU64 = std::sync::atomic::AtomicU64::new(0);
