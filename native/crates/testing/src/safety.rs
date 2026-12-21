//! Path checks for test files and folders: what counts as inside a project, and how a folder key compares.

use std::path::{Path, PathBuf};

/// A test file is a path inside the project: not empty, not an option, no parent steps, and not absolute.
pub fn is_safe_test_file(file: &str) -> bool {
    if file.is_empty() || file.starts_with('-') || file.contains("..") {
        return false;
    }
    if file.starts_with('/') || file.starts_with('\\') {
        return false;
    }
    let bytes = file.as_bytes();
    !(bytes.len() >= 2 && bytes[0].is_ascii_alphabetic() && bytes[1] == b':')
}

/// A comparable form of a folder path: forward slashes, no trailing slash, and lower case for Windows paths
/// (drive letter or UNC), which are case-insensitive.
pub fn normalize_folder(folder: &str) -> String {
    let slashed = folder.replace('\\', "/");
    let trimmed = slashed.trim_end_matches('/');
    let slashed = if trimmed.is_empty() {
        "/".to_owned()
    } else {
        trimmed.to_owned()
    };
    let windows = {
        let bytes = slashed.as_bytes();
        (bytes.len() >= 2 && bytes[0].is_ascii_alphabetic() && bytes[1] == b':')
            || slashed.starts_with("//")
    };
    if windows {
        slashed.to_lowercase()
    } else {
        slashed
    }
}

/// The real path of a file, or of the deepest folder that exists plus the missing rest, so a folder that
/// vanished still compares equal through a symlinked parent.
pub fn canonical_path(file: &Path) -> PathBuf {
    if let Ok(real) = std::fs::canonicalize(file) {
        return strip_verbatim(real);
    }
    match (file.parent(), file.file_name()) {
        (Some(parent), Some(name)) if parent != file => canonical_path(parent).join(name),
        _ => file.to_path_buf(),
    }
}

/// Windows canonical paths carry a `\\?\` prefix that the rest of the app does not expect.
fn strip_verbatim(path: PathBuf) -> PathBuf {
    let text = path.to_string_lossy().into_owned();
    match text.strip_prefix(r"\\?\") {
        Some(rest) if !rest.starts_with("UNC\\") => PathBuf::from(rest),
        _ => path,
    }
}
