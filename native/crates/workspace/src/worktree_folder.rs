//! Removing a worktree folder and its branch: the compare and session cleanup path that deletes a folder git may refuse to remove.

use crate::worktree_detach::detach_before_remove;
use crate::worktree_git::{git, GIT_TIMEOUT};
use crate::worktree_links::detach_links;
use crate::worktree_names::{is_own_branch, is_own_worktree};
use std::fs;
use std::io;
use std::path::Path;
use std::thread;
use std::time::Duration;

const REMOVE_ATTEMPTS: u64 = 6;
const REMOVE_RETRY_MS: u64 = 300;

/// A worktree and its branch to remove, with whether to force the removal.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct WorktreeRemoval {
    pub repo: String,
    pub path: String,
    pub branch: String,
    pub force: bool,
}

/// Why a path must not be deleted as a worktree folder: it is a link, or not a folder. None for a plain folder or one that is gone.
pub fn not_plain_folder(path: &Path) -> Option<String> {
    let info = fs::symlink_metadata(path).ok()?;
    (info.file_type().is_symlink() || !info.is_dir()).then(|| {
        format!(
            "{} is a link or not a folder, so it was left alone.",
            path.display()
        )
    })
}

fn is_locked_message(text: &str) -> bool {
    let lower = text.to_lowercase();
    [
        "permission denied",
        "being used by another process",
        "directory not empty",
        "resource busy",
    ]
    .iter()
    .any(|phrase| lower.contains(phrase))
}

/// Removes a worktree folder through git, retrying while Windows still holds it. Unlinks junctions first, so no file
/// outside the folder is deleted; without `force`, only once git would accept and never a link git tracks. Returns the reason the folder stayed, or None when it is gone.
pub fn remove_worktree_folder(repo: &Path, path: &Path, force: bool) -> Option<String> {
    if let Some(refused) = not_plain_folder(path) {
        return Some(refused);
    }
    if path.exists() {
        let refused = if force {
            detach_links(path)
        } else {
            detach_before_remove(repo, path)
        };
        if let Some(unsafe_reason) = refused {
            return Some(unsafe_reason);
        }
    }
    let target = path.to_string_lossy().into_owned();
    for attempt in 1..=REMOVE_ATTEMPTS {
        // git checks for new files itself, and the person's config must not hide them from it.
        let mut args = vec![
            "-c",
            "status.showUntrackedFiles=normal",
            "worktree",
            "remove",
        ];
        if force {
            args.push("--force");
        }
        args.push(&target);
        let removed = git(repo, &args, GIT_TIMEOUT);
        if removed.ok || !path.exists() {
            return None;
        }
        if removed
            .message
            .to_lowercase()
            .contains("is not a working tree")
        {
            return delete_leftover(path);
        }
        if !is_locked_message(&removed.message) || attempt >= REMOVE_ATTEMPTS {
            return Some(removed.error_or(&format!("git could not remove {}.", path.display())));
        }
        thread::sleep(Duration::from_millis(REMOVE_RETRY_MS * attempt));
    }
    None
}

/// Deletes a leftover folder git no longer knows, retrying briefly. Only ever called after the links are gone.
fn delete_leftover(path: &Path) -> Option<String> {
    if let Some(refused) = not_plain_folder(path) {
        return Some(refused);
    }
    let mut last_error: Option<io::Error> = None;
    for attempt in 1..=REMOVE_ATTEMPTS {
        match fs::remove_dir_all(path) {
            Ok(()) => return None,
            Err(error) if error.kind() == io::ErrorKind::NotFound => return None,
            Err(error) => {
                last_error = Some(error);
                thread::sleep(Duration::from_millis(REMOVE_RETRY_MS * attempt));
            }
        }
    }
    last_error.map(|error| format!("Could not delete {}: {error}", path.display()))
}

/// Removes a Dawsha-made worktree and, when asked, its Dawsha-made branch. Refuses anything Dawsha did not create.
pub fn remove_worktree(request: &WorktreeRemoval) -> Result<(), String> {
    if !is_own_branch(&request.branch) || !is_own_worktree(&request.path) {
        return Err(
            "Dawsha only removes worktrees and branches it created for a comparison or a preset."
                .to_string(),
        );
    }
    let repo = Path::new(&request.repo);
    let path = Path::new(&request.path);
    if path.exists() {
        if let Some(problem) = remove_worktree_folder(repo, path, request.force) {
            return Err(problem);
        }
    }
    git(repo, &["worktree", "prune"], GIT_TIMEOUT);
    let flag = if request.force { "-D" } else { "-d" };
    let deleted = git(repo, &["branch", flag, &request.branch], GIT_TIMEOUT);
    if !deleted.ok && !deleted.message.to_lowercase().contains("not found") {
        return Err(deleted.error_or(&format!("git could not delete {}.", request.branch)));
    }
    Ok(())
}
