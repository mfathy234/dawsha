//! The git work behind tidying up after a pull request ends: finding the project of a session folder, checking that its
//! worktree may go, and removing it. Every function runs git, so none is called on the window's thread.

use dawsha_workspace::{remove_worktree_safely, MainCheckouts, SafeRemoveRequest};
use std::path::Path;
use std::time::Instant;

/// What the check found: the worktree to remove once the session has ended, or none when the session runs in the main checkout.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct TidyPlan {
    /// The main checkout of the repository.
    pub repo: String,
    /// The linked worktree the session runs in.
    pub worktree: Option<String>,
    /// The commit the pull request ended on.
    pub head_sha: String,
    /// Only a checkout whose commits are all on the pull request may be removed.
    pub strict: bool,
}

impl TidyPlan {
    fn request(&self, path: &str, dry_run: bool) -> SafeRemoveRequest {
        SafeRemoveRequest {
            repo: self.repo.clone(),
            path: path.to_string(),
            branch: String::new(),
            head_sha: (!self.head_sha.is_empty()).then(|| self.head_sha.clone()),
            strict: self.strict,
            dry_run,
        }
    }
}

/// The main checkout the folder's repository belongs to, in the plain form settings are keyed by.
pub fn project_of(folder: &str) -> Option<String> {
    MainCheckouts::new()
        .main_checkout_of(folder, Instant::now())
        .and_then(|main| crate::recent::clean(&main))
}

/// Finds the session's worktree and checks, changing nothing, that it could be removed.
pub fn check(folder: &str, head_sha: &str, strict: bool) -> Result<TidyPlan, String> {
    if !Path::new(folder).is_dir() {
        return Err("The session folder could not be found or opened.".to_string());
    }
    let unread = || "Could not read the git checkout of the session.".to_string();
    let repo = project_of(folder).ok_or_else(unread)?;
    let tree = dawsha_git::repo_root(folder)
        .and_then(|root| crate::recent::clean(&root))
        .ok_or_else(unread)?;
    let plan = TidyPlan {
        worktree: (!crate::recent::same(&tree, &repo)).then_some(tree),
        repo,
        head_sha: head_sha.to_string(),
        strict,
    };
    if let Some(path) = plan.worktree.as_deref() {
        remove_worktree_safely(&plan.request(path, true))?;
    }
    Ok(plan)
}

/// Checks the worktree again and removes it. Call only after the session's process has exited.
pub fn remove(plan: &TidyPlan) -> Result<(), String> {
    match plan.worktree.as_deref() {
        Some(path) => remove_worktree_safely(&plan.request(path, false)),
        None => Ok(()),
    }
}

/// Whether `path` is `folder` itself or lies inside it, ignoring case.
pub fn inside(path: &str, folder: &str) -> bool {
    let normal = |value: &str| crate::recent::clean(value).map(|value| value.to_lowercase());
    match (normal(path), normal(folder)) {
        (Some(path), Some(folder)) => {
            let separator = crate::recent::separator(&folder);
            path == folder
                || path.starts_with(&format!(
                    "{}{separator}",
                    folder.trim_end_matches(separator)
                ))
        }
        _ => false,
    }
}
