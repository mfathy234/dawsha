//! Symlinks and directory junctions inside a worktree: finding them, unlinking them without touching their targets, and listing them for local-file scans.

use crate::worktree_include::WORKTREE_SKIP_DIRS;
use std::fs;
use std::io;
use std::path::{Path, PathBuf};

const MAX_LINK_SCAN_ENTRIES: usize = 400_000;
const MAX_WALK_DEPTH: usize = 32;
const MAX_WALK_ENTRIES: usize = 20_000;

/// Every symlink and junction under a folder, and whether the scan gave up before it finished.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct LinkScan {
    pub links: Vec<PathBuf>,
    /// More entries than can be checked, or a folder that could not be read: removing the folder is not safe to attempt.
    pub too_large: bool,
}

fn is_link(path: &Path) -> bool {
    fs::symlink_metadata(path).is_ok_and(|info| info.file_type().is_symlink())
}

/// Every symlink and junction under `root`. The walk never enters a link, so a junction to another checkout is listed, not read.
pub fn scan_links(root: &Path) -> LinkScan {
    let mut links = Vec::new();
    let mut pending = vec![root.to_path_buf()];
    let mut seen = 0usize;
    while let Some(dir) = pending.pop() {
        let entries = match fs::read_dir(&dir) {
            Ok(entries) => entries,
            Err(error) if error.kind() == io::ErrorKind::NotFound => continue,
            Err(_) => {
                return LinkScan {
                    links,
                    too_large: true,
                }
            }
        };
        for entry in entries.flatten() {
            seen += 1;
            if seen > MAX_LINK_SCAN_ENTRIES {
                return LinkScan {
                    links,
                    too_large: true,
                };
            }
            let full = entry.path();
            let Ok(kind) = entry.file_type() else {
                continue;
            };
            if kind.is_symlink() {
                links.push(full);
            } else if kind.is_dir() {
                pending.push(full);
            } else if !kind.is_file() && is_link(&full) {
                links.push(full);
            }
        }
    }
    LinkScan {
        links,
        too_large: false,
    }
}

fn is_gone(path: &Path) -> bool {
    matches!(fs::symlink_metadata(path), Err(error) if error.kind() == io::ErrorKind::NotFound)
}

/// Removes the link itself, never what it points to. A directory junction goes with remove_dir when remove_file refuses it.
fn unlink_one(path: &Path) -> bool {
    if fs::remove_file(path).is_err() && fs::remove_dir(path).is_err() {
        return false;
    }
    is_gone(path)
}

/// Unlinks every link in the list and checks each is gone. Returns the first one that stayed, or None.
pub fn unlink_all(links: &[PathBuf]) -> Option<PathBuf> {
    links.iter().find(|link| !unlink_one(link)).cloned()
}

/// Unlinks every link under a folder, then scans again to prove none is left. Returns why the folder is not safe to delete, or None.
pub fn detach_links(root: &Path) -> Option<String> {
    let first = scan_links(root);
    if first.too_large {
        return Some(format!(
            "{} is too large to check for links, so it was kept.",
            root.display()
        ));
    }
    if let Some(stuck) = unlink_all(&first.links) {
        return Some(format!(
            "Could not unlink {}, so {} was kept.",
            stuck.display(),
            root.display()
        ));
    }
    let second = scan_links(root);
    if second.too_large || !second.links.is_empty() {
        let blocker = second.links.first().map_or(root, PathBuf::as_path);
        return Some(format!(
            "{} is still a link, so {} was kept.",
            blocker.display(),
            root.display()
        ));
    }
    None
}

/// Relative paths (slash-separated) of every link in a checkout, skipping dependency folders and nested checkouts.
/// Git can walk through a junction while it lists ignored files, so local-file scans exclude these first.
pub fn include_link_paths(root: &Path) -> Result<Vec<String>, String> {
    let mut links = Vec::new();
    let mut visited = 0usize;
    walk_links(root, "", 0, &mut visited, &mut links)?;
    Ok(links)
}

fn walk_links(
    folder: &Path,
    prefix: &str,
    depth: usize,
    visited: &mut usize,
    links: &mut Vec<String>,
) -> Result<(), String> {
    if depth > MAX_WALK_DEPTH {
        return Err(
            "The local-file scan reached its folder depth limit. Narrow the project folder."
                .to_string(),
        );
    }
    let entries = fs::read_dir(folder).map_err(|error| error.to_string())?;
    for entry in entries {
        let entry = entry.map_err(|error| error.to_string())?;
        *visited += 1;
        if *visited > MAX_WALK_ENTRIES {
            return Err(
                "The local-file scan reached its file limit. Narrow the project folder."
                    .to_string(),
            );
        }
        let name = entry.file_name().to_string_lossy().into_owned();
        let rel = if prefix.is_empty() {
            name.clone()
        } else {
            format!("{prefix}/{name}")
        };
        let kind = entry.file_type().map_err(|error| error.to_string())?;
        if kind.is_symlink() {
            links.push(rel);
            continue;
        }
        if !kind.is_dir() || WORKTREE_SKIP_DIRS.contains(&name.to_lowercase().as_str()) {
            continue;
        }
        if !entry.path().join(".git").exists() {
            walk_links(&entry.path(), &rel, depth + 1, visited, links)?;
        }
    }
    Ok(())
}
