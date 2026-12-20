//! Starting an agent in a new worktree of the chosen folder: the worktree is made on a new branch from HEAD, off the window's
//! thread, and the agent then starts in it through the usual spawn. The crate's session worktree flow does the git work.

use dawsha_workspace::{
    create_session_worktree, PendingWorktrees, PersistPending, SessionWorktree, WorktreeStore,
};
use std::time::{Instant, SystemTime, UNIX_EPOCH};

/// The sentence shown when no folder is chosen.
pub const NO_FOLDER: &str = "Choose a folder first.";

/// A short id for a worktree's folder and branch: eight lowercase hex digits from the clock and the process.
pub fn short_id(now: SystemTime) -> String {
    let nanos = now
        .duration_since(UNIX_EPOCH)
        .map_or(0, |elapsed| elapsed.as_nanos());
    let clock = u32::try_from(nanos % u128::from(u32::MAX)).unwrap_or(0);
    let process = std::process::id();
    format!("{:08x}", clock ^ process.rotate_left(16))
}

/// Creates the session worktree of a folder on a new branch from HEAD. Nothing waits on a setup run: the native windows keep
/// no per-project setup command yet, so the pending registry is not kept.
pub fn create_worktree(folder: &str, short: &str) -> Result<SessionWorktree, String> {
    let persist: PersistPending = Box::new(|_| {});
    let mut store = WorktreeStore::new(PendingWorktrees::new(Vec::new(), persist));
    create_session_worktree(&mut store, folder, short, None, Instant::now())
}

/// The line shown once an agent has started in its new worktree.
pub fn started_text(branch: &str) -> String {
    format!("Started in a new worktree on {branch}.")
}
