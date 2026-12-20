//! Checks a project file path and resolves it to its real location, refusing anything that leaves the project.

use crate::containment::contains_project_path;
use crate::paths::{fold_case, inside_root, real_path};
use dawsha_git::{normalize_lexically, repo_root};
use std::path::{Path, PathBuf};

const NO_FOLDER: &str = "No project folder.";

/// A project file that passed every check: its root, its repo-relative path, its real location and that location relative to the real root.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ResolvedFile {
    pub root: PathBuf,
    pub rel: String,
    pub full: PathBuf,
    pub real_rel: String,
}

/// A file that was inside the project but is gone from disk, with what a save needs to write it again.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct MissingFile {
    pub root: PathBuf,
    pub real_root: PathBuf,
    pub scope: String,
    pub rel: String,
}

/// Why a path could not be resolved. `missing` is set only when the path was valid but the file no longer exists.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ResolveError {
    pub message: String,
    pub missing: Option<Box<MissingFile>>,
}

impl ResolveError {
    fn plain(message: impl Into<String>) -> Self {
        Self {
            message: message.into(),
            missing: None,
        }
    }
}

/// The path as a repo-relative text with forward slashes, refusing empty text, NUL bytes, absolute paths and `..` parts.
pub(crate) fn checked_relative(path: &str) -> Result<String, String> {
    if path.is_empty() || path.contains('\0') {
        return Err("Invalid file path.".to_string());
    }
    let absolute = path.starts_with('/') || path.starts_with('\\') || has_drive(path);
    if absolute || path.split(['\\', '/']).any(|part| part == "..") {
        return Err(outside(path));
    }
    Ok(path.replace('\\', "/"))
}

fn has_drive(path: &str) -> bool {
    let bytes = path.as_bytes();
    bytes.len() >= 2 && bytes[0].is_ascii_alphabetic() && bytes[1] == b':'
}

fn outside(rel: &str) -> String {
    format!("Path is outside the project: {rel}")
}

/// The path of `rel` under `root` when it stays inside it, built lexically; None for anything that escapes.
pub(crate) fn child_of(root: &Path, rel: &str) -> Option<PathBuf> {
    let full = normalize_lexically(&root.join(rel));
    inside_root(root, &full).then_some(full)
}

/// Whether a repo-relative path is inside a project's own sub folder (or the project is the whole repository).
pub(crate) fn in_scope(scope: &str, rel: &str) -> bool {
    if scope.is_empty() {
        return true;
    }
    let (scope, rel) = if cfg!(windows) {
        (scope.to_lowercase(), rel.to_lowercase())
    } else {
        (scope.to_string(), rel.to_string())
    };
    rel.starts_with(&format!("{scope}/"))
}

/// The part of `path` under `root` with forward slashes; None when it is not under it. Windows compares case-folded.
pub(crate) fn under(root: &Path, path: &Path) -> Option<String> {
    let rest = match path.strip_prefix(root) {
        Ok(rest) => rest.to_path_buf(),
        Err(_) if cfg!(windows) => fold_case(path)
            .strip_prefix(fold_case(root))
            .ok()?
            .to_path_buf(),
        Err(_) => return None,
    };
    Some(rest.to_string_lossy().replace('\\', "/"))
}

/// The real location of a project file, or None when it is not one (outside the project, or missing).
pub fn resolve_project_path(folder: &str, path: &str) -> Option<PathBuf> {
    resolve_project_file(folder, path)
        .ok()
        .map(|target| target.full)
}

/// Resolves a project file: the path is checked, then its real location (symlinks followed) must still be inside the
/// project's real root and inside the project's own sub folder.
pub fn resolve_project_file(folder: &str, path: &str) -> Result<ResolvedFile, ResolveError> {
    if folder.is_empty() {
        return Err(ResolveError::plain(NO_FOLDER));
    }
    let rel = checked_relative(path).map_err(ResolveError::plain)?;
    if cfg!(windows) && rel.contains(':') {
        return Err(ResolveError::plain(format!("Invalid file path: {rel}")));
    }
    let root = repo_root(folder).map_or_else(|| PathBuf::from(folder), PathBuf::from);
    let lexical = child_of(&root, &rel).ok_or_else(|| ResolveError::plain(outside(&rel)))?;
    let real_root = real_path(&root).ok_or_else(|| ResolveError::plain(NO_FOLDER))?;
    let real_folder = real_path(Path::new(folder)).ok_or_else(|| ResolveError::plain(NO_FOLDER))?;
    let scope = under(&real_root, &real_folder).unwrap_or_default();
    if !in_scope(&scope, &rel) {
        return Err(ResolveError::plain(outside(&rel)));
    }
    match real_path(&lexical) {
        Some(full) => {
            let real_rel = under(&real_root, &full)
                .filter(|text| !text.is_empty() && !text.starts_with(".."))
                .filter(|text| in_scope(&scope, text) && contains_project_path(&real_root, &full))
                .ok_or_else(|| ResolveError::plain(outside(&rel)))?;
            Ok(ResolvedFile {
                root,
                rel,
                full,
                real_rel,
            })
        }
        None => Err(ResolveError {
            message: format!("{rel} no longer exists."),
            missing: Some(Box::new(MissingFile {
                root,
                real_root,
                scope,
                rel,
            })),
        }),
    }
}
