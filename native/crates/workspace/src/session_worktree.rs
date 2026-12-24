//! The worktree a preset session starts in: a new branch from a commit, its local files copied, and its setup registered.

use crate::worktree_environment::{copy_worktree_environment, MAX_COPY_BYTES};
use crate::worktree_folder::{remove_worktree, WorktreeRemoval};
use crate::worktree_git::{git, SLOW_TIMEOUT};
use crate::worktree_names::{is_short_id, preset_worktree_names};
use crate::worktree_store::WorktreeStore;
use dawsha_git::repo_root;
use std::path::Path;
use std::time::Instant;

/// Where a session worktree starts: a commit, and the label its branch carries.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct SessionStart {
    pub commit: String,
    pub branch_label: String,
}

/// The worktree a session was created in.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct SessionWorktree {
    pub path: String,
    pub branch: String,
    /// A notice that does not stop the worktree from being used.
    pub warning: Option<String>,
}

/// A new worktree on a new branch from HEAD (or `start`), for one preset session. Its local files are copied and its setup
/// is registered; a failed copy rolls the new worktree back.
pub fn create_session_worktree(
    store: &mut WorktreeStore,
    folder: &str,
    short: &str,
    start: Option<&SessionStart>,
    now: Instant,
) -> Result<SessionWorktree, String> {
    if !is_short_id(short) {
        return Err("The worktree id is not valid.".to_string());
    }
    let root = repo_root(folder).ok_or_else(|| {
        "This project is not a git repository, so it cannot get its own worktree.".to_string()
    })?;
    let base = start.map_or("HEAD", |start| start.commit.as_str());
    if !is_valid_base(base) {
        return Err("The worktree base commit is invalid.".to_string());
    }
    let head = resolve_base(Path::new(&root), base)?;
    let label = start.map(|start| start.branch_label.as_str());
    let (path, branch) = preset_worktree_names(&root, short, label);
    if Path::new(&path).exists() {
        return Err(format!("The folder {path} already exists. Try again."));
    }
    let added = git(
        Path::new(&root),
        &["worktree", "add", "-b", &branch, &path, &head],
        SLOW_TIMEOUT,
    );
    if !added.ok {
        return Err(added.error_or(&format!("git could not create {path}.")));
    }
    if let Err(copy_error) =
        copy_worktree_environment(&mut store.main, &root, &path, MAX_COPY_BYTES, now)
    {
        return Err(rollback(&root, &path, &branch, copy_error));
    }
    store.pending.register(&path, &root);
    Ok(SessionWorktree {
        path,
        branch,
        warning: None,
    })
}

/// The full commit a base names, or the reason there is none (a repository without commits).
fn resolve_base(root: &Path, base: &str) -> Result<String, String> {
    let head = git(
        root,
        &["rev-parse", "--verify", &format!("{base}^{{commit}}")],
        SLOW_TIMEOUT,
    );
    if !head.ok {
        return Err(
            "This repository has no commits yet, so a worktree cannot start from HEAD.".to_string(),
        );
    }
    Ok(head.stdout)
}

/// Removes a worktree whose local-file copy failed, and reports the copy error with any removal problem added.
fn rollback(root: &str, path: &str, branch: &str, copy_error: String) -> String {
    let removed = remove_worktree(&WorktreeRemoval {
        repo: root.to_string(),
        path: path.to_string(),
        branch: branch.to_string(),
        force: true,
    });
    match removed {
        Ok(()) => copy_error,
        Err(problem) => format!("{copy_error} The new worktree could not be removed: {problem}"),
    }
}

/// Whether a commit id is one a session start can use: HEAD, or a 40 to 64 digit hexadecimal hash.
pub fn is_valid_base(commit: &str) -> bool {
    commit == "HEAD"
        || (40..=64).contains(&commit.len()) && commit.bytes().all(|byte| byte.is_ascii_hexdigit())
}
