//! Reads `git worktree list --porcelain -z` and picks out the linked worktrees Dawsha may clean up.

use crate::worktree_names::is_own_branch;
use crate::worktree_names::is_own_worktree;
use crate::worktree_paths::same_path_text;

/// One entry of `git worktree list`.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ListedWorktree {
    pub path: String,
    /// None for a detached head.
    pub branch: Option<String>,
    pub locked: bool,
    /// The commit checked out in it.
    pub head: String,
}

/// Reads the NUL-separated porcelain output: one entry per `worktree` field, with its branch and lock.
pub fn parse_worktree_list(stdout: &str) -> Vec<ListedWorktree> {
    let mut found: Vec<ListedWorktree> = Vec::new();
    for field in stdout.split('\0') {
        if let Some(path) = field.strip_prefix("worktree ") {
            found.push(ListedWorktree {
                path: path.to_string(),
                branch: None,
                locked: false,
                head: String::new(),
            });
        } else if let Some(last) = found.last_mut() {
            if let Some(head) = field.strip_prefix("HEAD ") {
                last.head = head.to_string();
            } else if field == "locked" || field.starts_with("locked ") {
                last.locked = true;
            } else if let Some(branch) = field.strip_prefix("branch ") {
                last.branch = Some(
                    branch
                        .strip_prefix("refs/heads/")
                        .unwrap_or(branch)
                        .to_string(),
                );
            }
        }
    }
    found
}

/// Every linked worktree of the project: everything after the main checkout, which git lists first.
pub fn linked_worktrees(listed: &[ListedWorktree]) -> &[ListedWorktree] {
    listed.get(1..).unwrap_or(&[])
}

/// The linked worktrees Dawsha made for sessions, on a Dawsha branch, that no open session uses.
pub fn leftover_worktrees(listed: &[ListedWorktree], open_paths: &[String]) -> Vec<ListedWorktree> {
    linked_worktrees(listed)
        .iter()
        .filter(|tree| {
            tree.branch
                .as_deref()
                .is_some_and(|branch| is_own_branch(branch) && is_own_worktree(&tree.path))
                && !open_paths
                    .iter()
                    .any(|open| same_path_text(open, &tree.path))
        })
        .cloned()
        .collect()
}
