//! How big a folder is. No link or junction is followed.

use crate::worktree_paths::on_this_pc;
use std::fs;
use std::path::Path;

/// What a folder holds.
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq)]
pub struct Measured {
    pub bytes: u64,
    /// A repository or worktree lies inside, which may hold work of its own.
    pub nested_repo: bool,
    /// Part of the folder could not be read.
    pub unreadable: bool,
}

impl Measured {
    /// Why a folder holding this cannot be deleted.
    pub fn lock(&self) -> Option<&'static str> {
        if self.nested_repo {
            Some("Holds another git repository")
        } else if self.unreadable {
            Some("Could not be checked")
        } else {
            None
        }
    }
}

/// Walks the folder and adds up its files. `own_checkout` allows the `.git` of the folder itself. None when `stop`
/// said so before the end.
pub fn measure(root: &Path, own_checkout: bool, stop: &dyn Fn() -> bool) -> Option<Measured> {
    let mut measured = Measured::default();
    if !on_this_pc(root) {
        measured.unreadable = true;
        return Some(measured);
    }
    let mut pending = vec![root.to_path_buf()];
    while let Some(folder) = pending.pop() {
        let Ok(entries) = fs::read_dir(&folder) else {
            measured.unreadable = true;
            continue;
        };
        for entry in entries {
            if stop() {
                return None;
            }
            let Ok((entry, kind)) = entry.and_then(|e| e.file_type().map(|kind| (e, kind))) else {
                measured.unreadable = true;
                continue;
            };
            let own = own_checkout && folder == root;
            if entry.file_name().eq_ignore_ascii_case(".git") && !own {
                measured.nested_repo = true;
            }
            if kind.is_symlink() {
                continue;
            }
            if kind.is_dir() {
                pending.push(entry.path());
            } else {
                let bytes = entry.metadata().map_or(0, |info| info.len());
                measured.bytes = measured.bytes.saturating_add(bytes);
            }
        }
    }
    Some(measured)
}
