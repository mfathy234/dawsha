//! Filesystem helpers for missions: absolute-path checks, canonical paths without Windows' verbatim prefix, and unique scratch folder names.

use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicU64, Ordering};
use std::time::{SystemTime, UNIX_EPOCH};

static COUNTER: AtomicU64 = AtomicU64::new(0);

/// The canonical form of an existing path, without the `\\?\` prefix Windows adds; None when the path does not exist.
pub fn canonical(path: &Path) -> Option<PathBuf> {
    let real = std::fs::canonicalize(path).ok()?;
    let text = real.to_string_lossy();
    match text.strip_prefix(r"\\?\") {
        Some(rest) if !rest.starts_with("UNC") => Some(PathBuf::from(rest)),
        _ => Some(real),
    }
}

/// True when two paths name the same existing location (case-insensitively on Windows).
pub fn same_location(a: &Path, b: &Path) -> bool {
    match (canonical(a), canonical(b)) {
        (Some(x), Some(y)) => {
            if cfg!(windows) {
                x.to_string_lossy().to_lowercase() == y.to_string_lossy().to_lowercase()
            } else {
                x == y
            }
        }
        _ => false,
    }
}

/// A folder name nobody else is using: the prefix, the process id, a clock reading and a counter.
pub fn unique_name(prefix: &str) -> String {
    let nanos = SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .map(|d| d.as_nanos())
        .unwrap_or(0);
    let count = COUNTER.fetch_add(1, Ordering::Relaxed);
    format!("{prefix}{}-{nanos:x}-{count}", std::process::id())
}

/// Whether a path string is absolute on the platform the mission runs on.
pub fn is_absolute(text: &str) -> bool {
    Path::new(text).is_absolute()
}
