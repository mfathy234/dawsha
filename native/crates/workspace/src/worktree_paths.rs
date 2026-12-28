//! Path comparisons for worktree folders: spelling-insensitive text, and real locations that survive symlinks and 8.3 names.

use dawsha_core::local_path::{is_local, stays_local};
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

/// Whether a file call on the path stays on this PC, links included.
pub(crate) fn on_this_pc(path: &Path) -> bool {
    is_local(path) && stays_local(path)
}

/// [`canonical_path`] for a folder of this PC; any other is left as written, without a file call.
pub(crate) fn local_real(path: &Path) -> PathBuf {
    if on_this_pc(path) {
        canonical_path(path)
    } else {
        path.to_path_buf()
    }
}

/// Whether the drive a full path starts on is there; an unplugged or disconnected one is not.
pub(crate) fn drive_connected(path: &Path) -> bool {
    path.ancestors()
        .last()
        .filter(|root| !root.as_os_str().is_empty())
        .is_none_or(Path::exists)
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
            &local_real(Path::new(a)).to_string_lossy(),
            &local_real(Path::new(b)).to_string_lossy(),
        )
}
