//! Path comparisons for worktree folders: spelling-insensitive text, and real locations that survive symlinks and 8.3 names.

use dawsha_git::real_path;
use std::path::{Path, PathBuf};

/// The real path of the deepest folder that exists, with the missing rest appended, so a vanished folder still compares
/// equal through a symlinked parent.
pub fn canonical_path(path: &Path) -> PathBuf {
    if let Some(real) = real_path(path) {
        return real;
    }
    match (path.parent(), path.file_name()) {
        (Some(parent), Some(name)) if parent != path => canonical_path(parent).join(name),
        _ => path.to_path_buf(),
    }
}

/// Two folder spellings compared as text: slashes unified, trailing separators dropped, case ignored.
pub fn same_path_text(a: &str, b: &str) -> bool {
    normalize_text(a) == normalize_text(b)
}

fn normalize_text(path: &str) -> String {
    path.replace('\\', "/").trim_end_matches('/').to_lowercase()
}

/// Whether two folders are the same, comparing their text and their real locations.
pub fn same_folder(a: &str, b: &str) -> bool {
    same_path_text(a, b)
        || same_path_text(
            &canonical_path(Path::new(a)).to_string_lossy(),
            &canonical_path(Path::new(b)).to_string_lossy(),
        )
}
