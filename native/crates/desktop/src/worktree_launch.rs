//! Starting an agent in a new worktree of the chosen folder: the worktree is made on a new branch, off the window's thread,
//! and the agent then starts in it through the usual spawn. The crate's session worktree flow does the git work.

use crate::worktree_picker::PickRow;
use crate::worktree_setup::{pending_path, store_at};
use dawsha_git::run_git;
use dawsha_workspace::{
    create_existing_branch_worktree, create_session_worktree, SessionStart, SessionWorktree,
};
use std::path::Path;
use std::time::{Duration, Instant, SystemTime, UNIX_EPOCH};

/// The sentence shown when no folder is chosen.
pub const NO_FOLDER: &str = "Choose a folder first.";

const RESOLVE_TIMEOUT: Duration = Duration::from_secs(15);

/// A short id for a worktree's folder and branch: eight lowercase hex digits from the clock and the process.
pub fn short_id(now: SystemTime) -> String {
    let nanos = now
        .duration_since(UNIX_EPOCH)
        .map_or(0, |elapsed| elapsed.as_nanos());
    let clock = u32::try_from(nanos % u128::from(u32::MAX)).unwrap_or(0);
    let process = std::process::id();
    format!("{:08x}", clock ^ process.rotate_left(16))
}

/// Creates the session worktree of a folder, from `start` or HEAD. Its pending setup is saved in the native data folder until
/// the setup finishes.
pub fn create_worktree(
    folder: &str,
    short: &str,
    start: Option<&SessionStart>,
) -> Result<SessionWorktree, String> {
    let mut store = store_at(pending_path());
    create_session_worktree(&mut store, folder, short, start, Instant::now())
}

/// Creates a session worktree on the picked existing local or remote branch.
pub fn create_existing_worktree(
    folder: &str,
    short: &str,
    branch: &str,
) -> Result<SessionWorktree, String> {
    let mut store = store_at(pending_path());
    create_existing_branch_worktree(&mut store, folder, short, branch, Instant::now())
}

/// The start a picked row gives: a new branch named after the typed name from HEAD, or from the tip of the chosen branch.
pub fn start_for(folder: &str, row: &PickRow) -> Result<SessionStart, String> {
    match row {
        PickRow::New(name) => Ok(SessionStart {
            commit: "HEAD".to_string(),
            branch_label: name.clone(),
        }),
        PickRow::Existing { name, .. } => Ok(SessionStart {
            commit: tip_of(folder, name)?,
            branch_label: name.clone(),
        }),
    }
}

fn tip_of(folder: &str, branch: &str) -> Result<String, String> {
    let spec = format!("{branch}^{{commit}}");
    let output = run_git(
        Path::new(folder),
        &["rev-parse", "--verify", &spec],
        RESOLVE_TIMEOUT,
    )
    .map_err(|_| format!("Could not read branch {branch}."))?;
    let commit = String::from_utf8_lossy(&output.stdout).trim().to_string();
    if !output.status.success() || commit.is_empty() {
        return Err(format!("Branch {branch} has no commit to start from."));
    }
    Ok(commit)
}

/// The line shown once an agent has started in its new worktree.
pub fn started_text(branch: &str) -> String {
    format!("Started in a new worktree on {branch}.")
}
