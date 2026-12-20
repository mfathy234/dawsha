//! Path helpers the workspace needs beyond the git crate's exports: real locations, case folding and strict containment.

use dawsha_git::normalize_lexically;
use std::path::{Path, PathBuf};

/// The real location of a path with symlinks and `..` resolved, in the plain form Windows shows (no `\\?\` prefix).
pub(crate) fn real_path(path: &Path) -> Option<PathBuf> {
    let real = std::fs::canonicalize(path).ok()?;
    let text = real.to_string_lossy();
    if let Some(unc) = text.strip_prefix(r"\\?\UNC\") {
        return Some(PathBuf::from(format!(r"\\{unc}")));
    }
    Some(match text.strip_prefix(r"\\?\") {
        Some(plain) => PathBuf::from(plain),
        None => real.clone(),
    })
}

/// The path with its letters lower-cased on Windows, the way the Electron comparisons fold case.
pub(crate) fn fold_case(path: &Path) -> PathBuf {
    if cfg!(windows) {
        PathBuf::from(path.to_string_lossy().to_lowercase())
    } else {
        path.to_path_buf()
    }
}

/// Whether `path` lies strictly inside `root` after both are normalised; the root itself does not count.
pub(crate) fn inside_root(root: &Path, path: &Path) -> bool {
    let root = normalize_lexically(root);
    let path = normalize_lexically(path);
    match path.strip_prefix(&root) {
        Ok(rest) => !rest.as_os_str().is_empty() && !rest.to_string_lossy().starts_with(".."),
        Err(_) => false,
    }
}
