//! Bytes used by the files under a folder, without following links and with a limit on how many entries are counted.

use std::fs;
use std::path::Path;

const MAX_ENTRIES: usize = 150_000;

/// The counted size, and whether the count stopped at the entry limit.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct FolderSize {
    pub bytes: u64,
    pub capped: bool,
}

/// Sums the regular files under `root`. Links and junctions are skipped, so a dependency link into another checkout adds nothing.
pub fn folder_size(root: &Path) -> FolderSize {
    let mut bytes: u64 = 0;
    let mut seen = 0usize;
    let mut pending = vec![root.to_path_buf()];
    while let Some(dir) = pending.pop() {
        let Ok(entries) = fs::read_dir(&dir) else {
            continue;
        };
        for entry in entries.flatten() {
            seen += 1;
            if seen > MAX_ENTRIES {
                return FolderSize {
                    bytes,
                    capped: true,
                };
            }
            let Ok(kind) = entry.file_type() else {
                continue;
            };
            if kind.is_symlink() {
                continue;
            }
            if kind.is_dir() {
                pending.push(entry.path());
            } else if kind.is_file() {
                bytes = bytes.saturating_add(entry.metadata().map_or(0, |info| info.len()));
            }
        }
    }
    FolderSize {
        bytes,
        capped: false,
    }
}
