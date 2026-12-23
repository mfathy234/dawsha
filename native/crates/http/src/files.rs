//! Safe JSON file operations and Dawsha 1 compatible workspace slugs.

use serde_json::Value;
use sha2::{Digest, Sha256};
use std::fs;
use std::io::Write;
use std::path::{Component, Path, PathBuf};
use std::sync::Mutex;
use unicode_normalization::UnicodeNormalization;

/// Creates the Dawsha 1 compatible normalized label and ten-character id hash.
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

/// Reads JSON only when its path stays inside a canonical boundary and crosses no links.
pub fn read_json_with_boundary<T: serde::de::DeserializeOwned>(
    path: &Path,
    fallback: T,
    boundary: &Path,
) -> Result<T, String> {
    validate_boundary(path, boundary)?;
    read_json(path, fallback)
}

/// Writes formatted JSON through a temporary file and rename.
pub fn atomic_json(path: &Path, value: &Value) -> Result<(), String> {
    atomic_json_with_boundary(path, value, None)
}

/// Writes JSON atomically after checking that the target and its existing ancestors stay inside a root.
pub fn atomic_json_with_boundary(
    path: &Path,
    value: &Value,
    boundary: Option<&Path>,
) -> Result<(), String> {
    let _writer = FILE_WRITER
        .lock()
        .map_err(|_| "HTTP storage is unavailable for writing.".to_owned())?;
    if let Some(root) = boundary {
        validate_boundary(path, root)?;
    } else {
        reject_link_ancestors(path)?;
    }
    write_atomic(path, value)
}

fn write_atomic(path: &Path, value: &Value) -> Result<(), String> {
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
    rename_with_retry(&temporary, path).map_err(|_| {
        let _ = fs::remove_file(&temporary);
        "The HTTP file could not be replaced.".to_owned()
    })
}

/// Confines a path to a canonical root and rejects links and Windows junctions on its route.
pub fn validate_boundary(path: &Path, boundary: &Path) -> Result<(), String> {
    let root = if boundary.is_absolute() {
        boundary.to_path_buf()
    } else {
        std::env::current_dir()
            .map_err(|_| "The HTTP storage boundary could not be resolved.".to_owned())?
            .join(boundary)
    };
    match fs::symlink_metadata(boundary) {
        Ok(info) if info.file_type().is_symlink() => {
            return Err("The HTTP workspace cannot contain symbolic links.".to_owned());
        }
        Ok(_) => {}
        Err(error) if error.kind() == std::io::ErrorKind::NotFound => {}
        Err(_) => return Err("The HTTP storage boundary could not be inspected.".to_owned()),
    }
    let absolute = if path.is_absolute() {
        path.to_path_buf()
    } else {
        std::env::current_dir()
            .map_err(|_| "The HTTP storage path could not be resolved.".to_owned())?
            .join(path)
    };
    if !within(&root, &absolute) {
        return Err("The HTTP storage path is outside its allowed folder.".to_owned());
    }
    let relative = absolute
        .strip_prefix(&root)
        .map_err(|_| "The HTTP storage path is outside its allowed folder.".to_owned())?;
    let mut current = root.clone();
    for part in relative.components() {
        if let Component::Normal(name) = part {
            current.push(name);
            match fs::symlink_metadata(&current) {
                Ok(info) if info.file_type().is_symlink() => {
                    return Err("The HTTP workspace cannot contain symbolic links.".to_owned());
                }
                Ok(_) => {}
                Err(error) if error.kind() == std::io::ErrorKind::NotFound => {}
                Err(_) => return Err("The HTTP storage path could not be inspected.".to_owned()),
            }
            if current.exists() {
                fs::canonicalize(&current)
                    .map_err(|_| "The HTTP storage path could not be resolved.".to_owned())?;
            }
        }
    }
    Ok(())
}

fn reject_link_ancestors(path: &Path) -> Result<(), String> {
    let mut current = path.to_path_buf();
    while let Some(parent) = current.parent() {
        match fs::symlink_metadata(&current) {
            Ok(info) if info.file_type().is_symlink() => {
                return Err("The HTTP workspace cannot contain symbolic links.".to_owned());
            }
            Ok(_) => {}
            Err(error) if error.kind() == std::io::ErrorKind::NotFound => {}
            Err(_) => return Err("The HTTP storage path could not be inspected.".to_owned()),
        }
        if parent == current {
            break;
        }
        current = parent.to_path_buf();
    }
    Ok(())
}

#[cfg(windows)]
fn rename_with_retry(from: &Path, to: &Path) -> std::io::Result<()> {
    for attempt in 0..5_u32 {
        match fs::rename(from, to) {
            Ok(()) => return Ok(()),
            Err(error) if attempt < 4 && matches!(error.raw_os_error(), Some(5 | 32 | 33)) => {
                std::thread::sleep(std::time::Duration::from_millis(
                    20 * u64::from(attempt + 1),
                ));
            }
            Err(error) => return Err(error),
        }
    }
    fs::rename(from, to)
}

#[cfg(not(windows))]
fn rename_with_retry(from: &Path, to: &Path) -> std::io::Result<()> {
    fs::rename(from, to)
}

static TEMP_SEQUENCE: std::sync::atomic::AtomicU64 = std::sync::atomic::AtomicU64::new(0);
static FILE_WRITER: Mutex<()> = Mutex::new(());
