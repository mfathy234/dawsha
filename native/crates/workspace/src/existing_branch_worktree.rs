//! Existing local and remote branch discovery and worktree creation for the session launcher.

use crate::worktree_environment::{copy_worktree_environment, MAX_COPY_BYTES};
use crate::worktree_git::{git, GIT_TIMEOUT, SLOW_TIMEOUT};
use crate::worktree_names::{is_short_id, preset_worktree_names};
use crate::worktree_store::WorktreeStore;
use dawsha_git::repo_root;
use std::path::Path;
use std::time::Instant;

/// A local branch or a remote tracking branch available for a worktree.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct ExistingBranch {
    /// The name shown in the branch picker.
    pub name: String,
    /// The remote tracking ref for a remote branch, or `None` for a local branch.
    pub remote: Option<String>,
    /// The worktree currently attached to this branch, when there is one.
    pub checked_out_at: Option<String>,
}

/// Lists local branches and remote tracking branches without contacting a remote.
pub fn list_existing_branches(folder: &str) -> Result<Vec<ExistingBranch>, String> {
    let root = repo_root(folder).ok_or_else(|| {
        "This project is not a git repository, so it has no branches to choose.".to_string()
    })?;
    let refs = git(
        Path::new(&root),
        &[
            "for-each-ref",
            "--format=%(refname:short)%09%(refname)",
            "refs/heads",
            "refs/remotes",
        ],
        GIT_TIMEOUT,
    );
    if !refs.ok {
        return Err(refs.error_or("Could not read the branches of this folder."));
    }
    let checked_out = checked_out_branches(Path::new(&root))?;
    let mut branches = Vec::new();
    for line in refs.stdout.lines() {
        let Some((name, reference)) = line.split_once('\t') else {
            continue;
        };
        if name.is_empty() || reference.ends_with("/HEAD") {
            continue;
        }
        let remote = reference.strip_prefix("refs/remotes/").map(str::to_string);
        if reference.starts_with("refs/heads/") || remote.is_some() {
            branches.push(ExistingBranch {
                name: name.to_string(),
                remote,
                checked_out_at: checked_out.get(reference).cloned(),
            });
        }
    }
    Ok(branches)
}

/// Creates a session worktree on a chosen local branch or remote tracking branch.
///
/// A remote name such as `origin/topic` creates a local `topic` branch that tracks that remote ref.
pub fn create_existing_branch_worktree(
    store: &mut WorktreeStore,
    folder: &str,
    short: &str,
    branch: &str,
    now: Instant,
) -> Result<crate::SessionWorktree, String> {
    if !is_short_id(short) {
        return Err("The worktree id is not valid.".to_string());
    }
    let root = repo_root(folder).ok_or_else(|| {
        "This project is not a git repository, so it cannot get its own worktree.".to_string()
    })?;
    let root_path = Path::new(&root);
    let local = git(
        root_path,
        &[
            "show-ref",
            "--verify",
            "--quiet",
            &format!("refs/heads/{branch}"),
        ],
        GIT_TIMEOUT,
    )
    .ok;
    let (branch_name, remote_ref) = if local {
        (branch.to_string(), None)
    } else {
        let Some((remote, name)) = branch.split_once('/') else {
            return Err(format!("Branch {branch} no longer exists."));
        };
        let reference = format!("refs/remotes/{remote}/{name}");
        let remote_exists = git(
            root_path,
            &["show-ref", "--verify", "--quiet", &reference],
            GIT_TIMEOUT,
        )
        .ok;
        if !remote_exists {
            return Err(format!("Branch {branch} no longer exists."));
        }
        (name.to_string(), Some(reference))
    };
    let valid = git(
        root_path,
        &["check-ref-format", "--branch", &branch_name],
        GIT_TIMEOUT,
    );
    if !valid.ok {
        return Err("That is not a valid branch name.".to_string());
    }
    let refs = git(root_path, &["worktree", "list", "--porcelain"], GIT_TIMEOUT);
    if !refs.ok {
        return Err(refs.error_or("Could not check which worktrees use this branch."));
    }
    let branch_ref = format!("refs/heads/{branch_name}");
    if let Some(path) = parse_checked_out(&refs.stdout).get(&branch_ref) {
        return Err(format!(
            "Branch {branch_name} is already checked out in {path}."
        ));
    }

    let (path, _) = preset_worktree_names(&root, short, None);
    if Path::new(&path).exists() {
        return Err(format!("The folder {path} already exists. Try again."));
    }
    let path_arg = path.as_str();
    let branch_arg = branch_name.as_str();
    let added = match remote_ref.as_deref() {
        Some(reference) => git(
            root_path,
            &[
                "worktree", "add", "-b", branch_arg, "--track", path_arg, reference,
            ],
            SLOW_TIMEOUT,
        ),
        None => git(
            root_path,
            &["worktree", "add", path_arg, branch_arg],
            SLOW_TIMEOUT,
        ),
    };
    if !added.ok {
        return Err(added.error_or(&format!("git could not create {path}.")));
    }
    if let Err(copy_error) =
        copy_worktree_environment(&mut store.main, &root, &path, MAX_COPY_BYTES, now)
    {
        // The branch was the user's before this call, so only the new folder is taken away.
        let removed = git(
            root_path,
            &["worktree", "remove", "--force", path_arg],
            SLOW_TIMEOUT,
        );
        let removed = if removed.ok {
            Ok(())
        } else {
            Err(removed.error_or("git could not remove it."))
        };
        return Err(match removed {
            Ok(()) => copy_error,
            Err(problem) => {
                format!("{copy_error} The new worktree could not be removed: {problem}")
            }
        });
    }
    store.pending.register(&path, &root);
    Ok(crate::SessionWorktree {
        path,
        branch: branch_name,
        warning: None,
    })
}

fn checked_out_branches(root: &Path) -> Result<std::collections::HashMap<String, String>, String> {
    let listed = git(root, &["worktree", "list", "--porcelain"], GIT_TIMEOUT);
    if !listed.ok {
        return Err(listed.error_or("Could not read the worktrees of this folder."));
    }
    Ok(parse_checked_out(&listed.stdout))
}

fn parse_checked_out(text: &str) -> std::collections::HashMap<String, String> {
    let mut worktree = String::new();
    let mut branches = std::collections::HashMap::new();
    for line in text.lines() {
        if let Some(path) = line.strip_prefix("worktree ") {
            worktree = path.to_string();
        } else if let Some(branch) = line.strip_prefix("branch ") {
            branches.insert(branch.to_string(), worktree.clone());
        }
    }
    branches
}
