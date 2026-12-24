//! The worktree cleanup for a project: lists its linked worktrees with what git says about each, and removes the chosen ones.

use crate::repo_lock::{try_lock_repo, REPO_BUSY};
use crate::worktree_folder::remove_worktree_folder;
use crate::worktree_git::{git, is_full_sha, GIT_TIMEOUT};
use crate::worktree_health::{is_risky, CleanupCandidate};
use crate::worktree_inspect::{
    default_bases, inspect_worktree, map_limited, refresh_remotes, InspectContext,
};
use crate::worktree_list::{
    leftover_worktrees, linked_worktrees, parse_worktree_list, ListedWorktree,
};
use crate::worktree_paths::same_folder;
use crate::worktree_plan::CleanupItem;
use std::collections::HashMap;
use std::path::Path;

const MAX_ITEMS: usize = 200;
const MAX_OPEN: usize = 1000;
const INSPECT_AT_ONCE: usize = 4;

/// Whether a text names something: not empty and without NUL.
fn is_text(value: &str) -> bool {
    !value.is_empty() && !value.contains('\0')
}

/// Options for listing: whether to fetch first, and the merged pull request heads.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct ListOptions {
    /// Fetch with --prune first; only when the user pressed Refresh.
    pub refresh: bool,
    /// Branch to head commit of pull requests known to be merged.
    pub merged_heads: HashMap<String, String>,
}

/// The listing: every linked worktree with its facts, and the fetch error when a refresh failed.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct CleanupList {
    pub candidates: Vec<CleanupCandidate>,
    pub fetch_error: Option<String>,
}

/// A removal the user asked for: the repository, the open sessions and the chosen rows.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct CleanupRequest {
    pub repo: String,
    pub open_paths: Vec<String>,
    pub items: Vec<CleanupItem>,
    pub merged_heads: HashMap<String, String>,
}

/// A row the removal could not finish, with the sentence to show.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct CleanupFailure {
    pub path: String,
    pub error: String,
}

/// What the removal did: removed folders, deleted branches and the rows that were kept.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct CleanupOutcome {
    pub removed: Vec<String>,
    pub branches_deleted: Vec<String>,
    pub failed: Vec<CleanupFailure>,
}

#[derive(Debug, Default)]
struct RowOutcome {
    failure: Option<CleanupFailure>,
    branch_deleted: Option<String>,
}

fn failure(path: &str, error: impl Into<String>) -> RowOutcome {
    RowOutcome {
        failure: Some(CleanupFailure {
            path: path.to_string(),
            error: error.into(),
        }),
        branch_deleted: None,
    }
}

fn read_trees(folder: &str) -> Result<Vec<ListedWorktree>, String> {
    let listed = git(
        Path::new(folder),
        &["worktree", "list", "--porcelain", "-z"],
        GIT_TIMEOUT,
    );
    if !listed.ok {
        return Err("This project is not a git repository.".to_string());
    }
    Ok(parse_worktree_list(&listed.stdout))
}

fn open_list(values: &[String]) -> Vec<String> {
    values
        .iter()
        .filter(|value| is_text(value))
        .take(MAX_OPEN)
        .cloned()
        .collect()
}

fn merged_heads_of(heads: &HashMap<String, String>) -> HashMap<String, String> {
    heads
        .iter()
        .filter(|(_, sha)| is_full_sha(sha))
        .take(MAX_OPEN)
        .map(|(branch, sha)| (branch.clone(), sha.clone()))
        .collect()
}

fn context_for(
    main: &str,
    open_paths: &[String],
    merged_heads: &HashMap<String, String>,
) -> InspectContext {
    InspectContext {
        main: main.to_string(),
        bases: default_bases(Path::new(main)),
        open_paths: open_list(open_paths),
        merged_heads: merged_heads_of(merged_heads),
    }
}

/// Every linked worktree of the project with what git says about it. `refresh` fetches first, because the user asked for it.
pub fn list_cleanup(
    folder: &str,
    open_paths: &[String],
    options: &ListOptions,
) -> Result<CleanupList, String> {
    if !is_text(folder) {
        return Err("Choose a project first.".to_string());
    }
    let trees = read_trees(folder)?;
    let Some(main) = trees.first().map(|tree| tree.path.clone()) else {
        return Ok(CleanupList {
            candidates: Vec::new(),
            fetch_error: None,
        });
    };
    let fetch_error = if options.refresh {
        refresh_remotes(Path::new(&main))
    } else {
        None
    };
    let context = context_for(&main, open_paths, &options.merged_heads);
    let candidates = map_limited(linked_worktrees(&trees), INSPECT_AT_ONCE, |tree| {
        inspect_worktree(&context, tree)
    });
    Ok(CleanupList {
        candidates,
        fetch_error,
    })
}

/// How many leftover worktrees from closed sessions a project has; cheap, for the notice.
pub fn count_cleanup(folder: &str, open_paths: &[String]) -> usize {
    if !is_text(folder) {
        return 0;
    }
    read_trees(folder).map_or(0, |trees| {
        leftover_worktrees(&trees, &open_list(open_paths))
            .iter()
            .filter(|tree| Path::new(&tree.path).exists())
            .count()
    })
}

fn valid_items(items: &[CleanupItem]) -> Vec<CleanupItem> {
    items
        .iter()
        .take(MAX_ITEMS)
        .filter(|item| is_text(&item.path))
        .cloned()
        .collect()
}

fn delete_branch(context: &InspectContext, branch: &str, path: &str) -> Option<CleanupFailure> {
    let main = Path::new(&context.main);
    let soft = git(main, &["branch", "-d", branch], GIT_TIMEOUT);
    if soft.ok {
        return None;
    }
    let forced = git(main, &["branch", "-D", branch], GIT_TIMEOUT);
    if forced.ok {
        return None;
    }
    Some(CleanupFailure {
        path: path.to_string(),
        error: format!(
            "The folder is gone, but git kept {branch}: {}",
            soft.message
        ),
    })
}

fn remove_one(
    context: &InspectContext,
    tree: &ListedWorktree,
    item: &CleanupItem,
    merged: bool,
) -> RowOutcome {
    let main = Path::new(&context.main);
    let tree_path = Path::new(&tree.path);
    if tree.locked {
        git(main, &["worktree", "unlock", &tree.path], GIT_TIMEOUT);
    }
    let problem = if tree_path.exists() {
        remove_worktree_folder(main, tree_path, item.force)
    } else {
        None
    };
    if let Some(problem) = problem {
        return failure(&item.path, problem);
    }
    git(main, &["worktree", "prune"], GIT_TIMEOUT);
    if !item.delete_branch || !merged || item.branch.is_empty() {
        return RowOutcome::default();
    }
    match delete_branch(context, &item.branch, &item.path) {
        Some(branch_failure) => RowOutcome {
            failure: Some(branch_failure),
            branch_deleted: None,
        },
        None => RowOutcome {
            failure: None,
            branch_deleted: Some(item.branch.clone()),
        },
    }
}

fn remove_checked(
    context: &InspectContext,
    trees: &[ListedWorktree],
    item: &CleanupItem,
) -> RowOutcome {
    let Some(tree) = trees
        .iter()
        .find(|candidate| same_folder(&candidate.path, &item.path))
    else {
        return failure(
            &item.path,
            "That worktree is gone or was changed since the list was made.",
        );
    };
    if tree.branch.as_deref().unwrap_or("") != item.branch {
        return failure(
            &item.path,
            "That worktree is gone or was changed since the list was made.",
        );
    }
    let health = inspect_worktree(context, tree);
    if health.in_use {
        return failure(
            &item.path,
            "A session is using that worktree, so it was kept.",
        );
    }
    if is_risky(&health) && !item.force {
        return failure(
            &item.path,
            "It gained uncommitted or unpushed work since the list was made, so it was kept.",
        );
    }
    remove_one(context, tree, item, health.merged)
}

fn run_locked(
    context: &InspectContext,
    trees: &[ListedWorktree],
    items: &[CleanupItem],
) -> CleanupOutcome {
    let linked = linked_worktrees(trees);
    let mut outcome = CleanupOutcome::default();
    for item in items {
        let done = remove_checked(context, linked, item);
        if let Some(branch) = done.branch_deleted {
            outcome.branches_deleted.push(branch);
        }
        match done.failure {
            Some(problem) => outcome.failed.push(problem),
            None => outcome.removed.push(item.path.clone()),
        }
    }
    outcome
}

/// Removes the chosen worktrees. Each item is matched against git's own list and inspected again right before removal:
/// a worktree a session uses is never removed, and one that turned risky is kept unless the item says to force it.
pub fn run_cleanup(request: &CleanupRequest) -> Result<CleanupOutcome, String> {
    let chosen = valid_items(&request.items);
    if !is_text(&request.repo) || chosen.is_empty() {
        return Err("Choose at least one worktree to remove.".to_string());
    }
    let trees = read_trees(&request.repo)?;
    let Some(main) = trees.first().map(|tree| tree.path.clone()) else {
        return Err("This project is not a git repository.".to_string());
    };
    let _lock = try_lock_repo(&main).ok_or_else(|| REPO_BUSY.to_string())?;
    let context = context_for(&main, &request.open_paths, &request.merged_heads);
    Ok(run_locked(&context, &trees, &chosen))
}
