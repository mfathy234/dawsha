//! Merging a session worktree back into the branch the main folder has checked out: what changed, the merge itself and
//! the removal afterwards. Only worktrees and branches Dawsha made are accepted, and a failed merge is aborted.

use crate::repo_lock::{try_lock_repo, REPO_BUSY};
use crate::worktree_folder::{remove_worktree, WorktreeRemoval};
use crate::worktree_git::{git, GIT_TIMEOUT};
use crate::worktree_names::{is_own_branch, is_own_worktree};
use crate::worktree_paths::{canonical_path, same_path_text};
use std::path::Path;
use std::time::Duration;

const MERGE_TIMEOUT: Duration = Duration::from_secs(120);
const CONFLICTS_SHOWN: usize = 8;

/// One changed file of the worktree's branch; the counts are None for a binary file.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct MergeFile {
    pub path: String,
    pub added: Option<u64>,
    pub removed: Option<u64>,
}

/// What the Merge back dialog shows, read fresh from git each time.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct MergeOverview {
    /// The main folder of the repository.
    pub repo: String,
    pub path: String,
    pub branch: String,
    /// The branch the main folder has checked out; None while it is detached.
    pub base: Option<String>,
    pub ahead: usize,
    pub files: Vec<MergeFile>,
    pub worktree_dirty: usize,
    pub base_dirty: usize,
    pub last_subject: String,
}

fn same(left: &str, right: &str) -> bool {
    same_path_text(left, right)
        || same_path_text(
            &canonical_path(Path::new(left)).to_string_lossy(),
            &canonical_path(Path::new(right)).to_string_lossy(),
        )
}

/// The main folder and branch of a linked worktree Dawsha made, checked against git's own list.
fn verify(path: &str) -> Result<(String, String), String> {
    if path.is_empty() || path.contains('\0') {
        return Err("Merge back needs a repository and a worktree.".to_string());
    }
    let listed = git(
        Path::new(path),
        &["worktree", "list", "--porcelain", "-z"],
        GIT_TIMEOUT,
    );
    if !listed.ok {
        return Err("The project is not a git repository.".to_string());
    }
    let trees: Vec<&str> = listed
        .stdout
        .split('\0')
        .filter_map(|field| field.trim_start().strip_prefix("worktree "))
        .collect();
    let gone = "That worktree is gone or is not part of this project.";
    let (main, linked) = trees.split_first().ok_or(gone)?;
    if !linked.iter().any(|tree| same(tree, path)) {
        return Err(gone.to_string());
    }
    if !is_own_worktree(path.trim_end_matches(['\\', '/'])) {
        return Err(
            "Dawsha only merges worktrees it created for a preset or a comparison.".to_string(),
        );
    }
    let head = git(
        Path::new(path),
        &["rev-parse", "--abbrev-ref", "HEAD"],
        GIT_TIMEOUT,
    );
    if !head.ok || !is_own_branch(&head.stdout) {
        return Err("The worktree is not on a branch Dawsha created.".to_string());
    }
    Ok(((*main).to_string(), head.stdout))
}

fn dirty_count(folder: &str, untracked: &str) -> Result<usize, String> {
    let status = git(
        Path::new(folder),
        &["status", "--porcelain", untracked],
        GIT_TIMEOUT,
    );
    if !status.ok {
        return Err(status.error_or("Could not check for uncommitted files."));
    }
    Ok(status
        .stdout
        .lines()
        .filter(|line| !line.trim().is_empty())
        .count())
}

fn numstat(text: &str) -> Vec<MergeFile> {
    let mut parts = text.split('\0');
    let mut files = Vec::new();
    while let Some(record) = parts.next() {
        let mut fields = record.trim_start().splitn(3, '\t');
        let (Some(added), Some(removed), Some(path)) =
            (fields.next(), fields.next(), fields.next())
        else {
            continue;
        };
        // A rename has an empty path here, with the old and new names in the next two records.
        let path = if path.is_empty() {
            let _old = parts.next();
            parts.next().unwrap_or_default()
        } else {
            path
        };
        files.push(MergeFile {
            path: path.to_string(),
            added: added.parse().ok(),
            removed: removed.parse().ok(),
        });
    }
    files
}

/// Reads what the worktree at `path` changed against the branch it would be merged into.
pub fn merge_overview(path: &str) -> Result<MergeOverview, String> {
    let (repo, branch) = verify(path)?;
    let main = Path::new(&repo);
    let head = git(main, &["rev-parse", "--abbrev-ref", "HEAD"], GIT_TIMEOUT);
    let base = Some(head.stdout).filter(|name| head.ok && !name.is_empty() && name != "HEAD");
    let against = base.as_deref().unwrap_or("HEAD");
    let ahead = git(
        main,
        &["rev-list", "--count", &format!("{against}..{branch}")],
        GIT_TIMEOUT,
    );
    if !ahead.ok {
        return Err(ahead.error_or("Could not count the worktree's commits."));
    }
    let changed = git(
        main,
        &["diff", "--numstat", "-z", &format!("{against}...{branch}")],
        GIT_TIMEOUT,
    );
    let subject = git(main, &["log", "-1", "--format=%s", &branch], GIT_TIMEOUT);
    Ok(MergeOverview {
        path: path.to_string(),
        ahead: ahead.stdout.parse().unwrap_or(0),
        files: numstat(&changed.stdout),
        worktree_dirty: dirty_count(path, "--untracked-files=all")?,
        base_dirty: dirty_count(&repo, "--untracked-files=no")?,
        last_subject: subject.stdout,
        repo,
        branch,
        base,
    })
}

fn files_word(count: usize) -> String {
    let plural = if count == 1 { "" } else { "s" };
    format!("{count} uncommitted file{plural}")
}

/// Why the branch cannot be merged now, or None when it can.
pub fn merge_refusal(overview: &MergeOverview) -> Option<String> {
    if overview.base.is_none() {
        return Some("The main folder has no branch checked out, so there is nothing to merge into. Check out a branch there first.".to_string());
    }
    if overview.base_dirty > 0 {
        return Some(format!("The main folder has {}. Commit or stash them there first, so the merge cannot mix with your own work.", files_word(overview.base_dirty)));
    }
    if overview.worktree_dirty > 0 {
        return Some(format!(
            "The worktree has {} that a merge would leave behind. Commit them first.",
            files_word(overview.worktree_dirty)
        ));
    }
    (overview.ahead == 0)
        .then(|| "There is nothing to merge: this branch has no commits of its own.".to_string())
}

fn conflict_text(base: &str, conflicts: &[&str]) -> String {
    let shown = conflicts
        .iter()
        .take(CONFLICTS_SHOWN)
        .copied()
        .collect::<Vec<_>>()
        .join(", ");
    let more = if conflicts.len() > CONFLICTS_SHOWN {
        format!(" and {} more", conflicts.len() - CONFLICTS_SHOWN)
    } else {
        String::new()
    };
    format!(
        "Merging into {base} conflicts in {shown}{more}. The merge was aborted and nothing changed."
    )
}

fn merging(main: &Path) -> bool {
    git(
        main,
        &["rev-parse", "-q", "--verify", "MERGE_HEAD"],
        GIT_TIMEOUT,
    )
    .ok
}

/// `git merge --no-ff` of the worktree's branch in the main folder. A merge that fails is aborted and reports why.
pub fn merge_worktree(path: &str) -> Result<String, String> {
    let (repo, _) = verify(path)?;
    let _lock = try_lock_repo(&repo).ok_or_else(|| REPO_BUSY.to_string())?;
    let overview = merge_overview(path)?;
    if let Some(refusal) = merge_refusal(&overview) {
        return Err(refusal);
    }
    let base = overview.base.ok_or("There is no branch to merge into.")?;
    let main = Path::new(&repo);
    // A merge someone else started must not be the one aborted below.
    if merging(main) {
        return Err(
            "The main folder has a merge in progress. Finish or abort it there first.".to_string(),
        );
    }
    let branch = overview.branch;
    let message = format!("Merge branch '{branch}' into {base}");
    let merged = git(
        main,
        &["merge", "--no-ff", "--no-edit", "-m", &message, &branch],
        MERGE_TIMEOUT,
    );
    if merged.ok {
        return Ok(format!("Merged {branch} into {base}."));
    }
    let conflicted = git(
        main,
        &["diff", "--name-only", "--diff-filter=U"],
        GIT_TIMEOUT,
    );
    if merging(main) && !git(main, &["merge", "--abort"], MERGE_TIMEOUT).ok {
        return Err(format!(
            "The merge failed and could not be undone. Run git merge --abort in {repo}."
        ));
    }
    let conflicts: Vec<&str> = conflicted
        .stdout
        .lines()
        .map(str::trim)
        .filter(|line| !line.is_empty())
        .collect();
    Err(if conflicts.is_empty() {
        merged.error_or("git could not merge the branch.")
    } else {
        conflict_text(&base, &conflicts)
    })
}

/// Removes a merged worktree and its branch. `ahead` and `dirty` are what the confirmation named as lost: work that
/// appeared since then keeps the worktree.
pub fn remove_merged_worktree(path: &str, ahead: usize, dirty: usize) -> Result<(), String> {
    let now = merge_overview(path)?;
    if now.ahead > ahead || now.worktree_dirty > dirty {
        return Err("The worktree gained work since you confirmed, so it was kept.".to_string());
    }
    let _lock = try_lock_repo(&now.repo).ok_or_else(|| REPO_BUSY.to_string())?;
    remove_worktree(&WorktreeRemoval {
        repo: now.repo,
        path: now.path,
        branch: now.branch,
        force: ahead > 0 || dirty > 0,
    })
}
