//! Opening the pull request of a run's collecting branch, through the same flow the Delivery page uses. It pushes,
//! so it only ever follows the person's confirmed click.

use dawsha_devops::flow::ActionResult;
use dawsha_git::{run_git, QUICK_TIMEOUT};
use std::path::Path;

const NO_FOLDER: &str = "The branch of this work is not checked out anywhere. Nothing was pushed.";

/// The folder of the worktree that has `branch` checked out, from `git worktree list --porcelain`.
pub fn worktree_of(listing: &str, branch: &str) -> Option<String> {
    let wanted = format!("branch refs/heads/{branch}");
    let mut folder = None;
    for line in listing.lines() {
        if let Some(path) = line.strip_prefix("worktree ") {
            folder = Some(path);
        } else if line == wanted {
            return folder.map(str::to_owned);
        }
    }
    None
}

/// Pushes the branch and opens its pull request; gives the address when the host names one.
pub fn open(
    project: &str,
    branch: &str,
    title: &str,
    body: &str,
) -> Result<Option<String>, String> {
    let project = Path::new(project);
    if !dawsha_core::local_path::is_local(project) {
        return Err("Network and device paths are not used.".to_owned());
    }
    let listed = run_git(project, &["worktree", "list", "--porcelain"], QUICK_TIMEOUT)
        .map_err(|_| "Git could not list the worktrees of this project.".to_owned())?;
    let folder = worktree_of(&String::from_utf8_lossy(&listed.stdout), branch)
        .filter(|folder| dawsha_core::local_path::is_local(Path::new(folder)))
        .ok_or_else(|| NO_FOLDER.to_owned())?;
    match crate::delivery_load::create_pull_request(&folder, title, body, "", false) {
        ActionResult::Done { url, .. } => Ok(url),
        ActionResult::Refused { error } => Err(error),
    }
}
