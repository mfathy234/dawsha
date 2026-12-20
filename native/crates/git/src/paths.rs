//! Path text helpers that mirror the Electron code: slash-normalised, case-folded on Windows, lexically resolved.

use std::collections::HashSet;
use std::path::{Component, Path, PathBuf};

/// Whether a string is an absolute POSIX, UNC, or Windows drive path.
pub fn is_absolute_path(path: &str) -> bool {
    path.starts_with('/')
        || path.starts_with("\\\\")
        || matches!(path.as_bytes(), [drive, b':', sep, ..] if drive.is_ascii_alphabetic() && (*sep == b'\\' || *sep == b'/'))
}

/// The text with backslashes turned into slashes and trailing slashes removed.
pub(crate) fn normal(path: &str) -> String {
    path.replace('\\', "/").trim_end_matches('/').to_string()
}

/// The normalised text in lower case, used to compare folders that may differ only in case.
pub(crate) fn comparable(path: &str) -> String {
    normal(path).to_lowercase()
}

/// Folders that differ only by case, slashes or a trailing slash count once; the first spelling is kept.
pub fn dedupe_roots(roots: &[String]) -> Vec<String> {
    let mut seen = HashSet::new();
    roots
        .iter()
        .filter(|root| seen.insert(comparable(root)))
        .cloned()
        .collect()
}

/// The last part of a folder path, or the path itself when it has no name.
pub fn folder_name(folder: &str) -> String {
    normal(folder)
        .rsplit('/')
        .next()
        .filter(|name| !name.is_empty())
        .map_or_else(|| folder.to_string(), str::to_string)
}

/// Resolves `.` and `..` in a path without touching the file system, after making it absolute.
pub fn resolve_path(folder: &str) -> PathBuf {
    let absolute = std::path::absolute(folder).unwrap_or_else(|_| PathBuf::from(folder));
    normalize_lexically(&absolute)
}

/// Removes `.` and `..` components from a path without reading the file system.
pub fn normalize_lexically(path: &Path) -> PathBuf {
    let mut out = PathBuf::new();
    for component in path.components() {
        match component {
            Component::CurDir => {}
            Component::ParentDir => {
                out.pop();
            }
            other => out.push(other.as_os_str()),
        }
    }
    out
}

/// The real location of a path with symlinks and `..` resolved, in the plain form Windows shows (no `\\?\` prefix).
pub fn real_path(path: &Path) -> Option<PathBuf> {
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
pub fn fold_case(path: &Path) -> PathBuf {
    if cfg!(windows) {
        PathBuf::from(path.to_string_lossy().to_lowercase())
    } else {
        path.to_path_buf()
    }
}

/// Whether two resolved paths are the same folder, ignoring case on Windows.
pub fn same_path(a: &Path, b: &Path) -> bool {
    fold_case(a) == fold_case(b)
}

/// Whether `path` lies strictly inside `root`. Both are resolved first; a name that starts with `..` counts as outside,
/// as the Electron check does.
pub fn inside_root(root: &Path, path: &Path) -> bool {
    let root = normalize_lexically(root);
    let path = normalize_lexically(path);
    match path.strip_prefix(&root) {
        Ok(rest) => {
            let text = rest.to_string_lossy();
            !text.is_empty() && !text.starts_with("..") && !rest.is_absolute()
        }
        Err(_) => false,
    }
}

/// Whether `path` is the same folder as `root` or lies inside it.
pub fn contains_or_same(root: &Path, path: &Path) -> bool {
    same_path(root, path) || inside_root(&fold_case(root), &fold_case(path))
}
