//! Resolves a checkout-relative path to a real file or folder, refusing anything that escapes the checkout (main/runCommands/paths.ts).

use std::fs;
use std::path::{Component, Path, PathBuf};

use crate::error::{ServiceError, ServiceResult};
use crate::run_commands::safe_run_relative_path;

const OUTSIDE: &str = "Path is outside the selected checkout.";

/// Removes the `\\?\` verbatim prefix Windows adds to canonical paths so they compare with plain ones.
pub fn plain_path(path: PathBuf) -> PathBuf {
    let text = path.to_string_lossy().into_owned();
    match text.strip_prefix(r"\\?\") {
        Some(rest) if !rest.starts_with("UNC\\") => PathBuf::from(rest),
        _ => path,
    }
}

fn is_inside(base: &Path, candidate: &Path) -> bool {
    match candidate.strip_prefix(base) {
        Ok(rest) => !rest.components().any(|part| {
            matches!(
                part,
                Component::ParentDir | Component::Prefix(_) | Component::RootDir
            )
        }),
        Err(_) => false,
    }
}

/// Resolves `input` under `root`, checks every segment is not a symlink, and returns the canonical path.
/// With `directory` the result must be a folder, otherwise a file.
pub fn run_path(root: &Path, input: &str, directory: bool) -> ServiceResult<PathBuf> {
    if !safe_run_relative_path(input) {
        return Err(ServiceError::new(OUTSIDE));
    }
    let base = plain_path(fs::canonicalize(root)?);
    let file = base.join(input);
    let relative = file
        .strip_prefix(&base)
        .map_err(|_| ServiceError::new(OUTSIDE))?;
    let mut current = base.clone();
    for part in relative.components() {
        current.push(part);
        if fs::symlink_metadata(&current)?.file_type().is_symlink() {
            return Err(ServiceError::new(
                "Symlink paths are not allowed for run commands.",
            ));
        }
    }
    let canonical = plain_path(fs::canonicalize(&file)?);
    if !is_inside(&base, &canonical) {
        return Err(ServiceError::new(OUTSIDE));
    }
    let stat = fs::symlink_metadata(&canonical)?;
    let usable = if directory {
        stat.is_dir()
    } else {
        stat.is_file()
    };
    if !usable {
        return Err(ServiceError::new(if directory {
            "Working directory is unavailable."
        } else {
            "Configuration file is unavailable."
        }));
    }
    Ok(canonical)
}
