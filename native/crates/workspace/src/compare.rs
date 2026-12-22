//! "Ask two agents": the two worktrees of a comparison and what each holds. Removal goes through `remove_worktree`.

use crate::worktree_environment::{copy_worktree_environment, MAX_COPY_BYTES};
use crate::worktree_folder::{remove_worktree, WorktreeRemoval};
use crate::worktree_git::{git, GIT_TIMEOUT, SLOW_TIMEOUT};
use crate::worktree_names::{is_own_branch, is_short_id};
use crate::worktree_store::WorktreeStore;
use std::path::Path;
use std::time::Instant;

/// One side of a comparison: its folder and branch.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct CompareSide {
    pub path: String,
    pub branch: String,
}

/// What a folder can do for a comparison.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct RepoProbe {
    pub is_repo: bool,
    pub has_commits: bool,
    pub branch: Option<String>,
}

/// What a side's worktree holds that exists nowhere else.
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq)]
pub struct SideStatus {
    pub exists: bool,
    pub dirty_files: usize,
    pub commits: usize,
}

/// `<folder>-compare-<short>-a` on `compare/<short>-a`, and the same for `b`.
pub fn compare_sides(folder: &str, short: &str) -> [CompareSide; 2] {
    let trimmed = folder.trim_end_matches(['\\', '/']);
    ["a", "b"].map(|slot| CompareSide {
        path: format!("{trimmed}-compare-{short}-{slot}"),
        branch: format!("compare/{short}-{slot}"),
    })
}

pub fn probe_repo(folder: &str) -> RepoProbe {
    let at = Path::new(folder);
    let inside = git(at, &["rev-parse", "--is-inside-work-tree"], GIT_TIMEOUT);
    if !inside.ok || inside.stdout != "true" {
        return RepoProbe::default();
    }
    let head = git(at, &["rev-parse", "--verify", "HEAD"], GIT_TIMEOUT);
    let branch = git(at, &["rev-parse", "--abbrev-ref", "HEAD"], GIT_TIMEOUT);
    RepoProbe {
        is_repo: true,
        has_commits: head.ok,
        branch: branch.ok.then_some(branch.stdout),
    }
}

fn discard(repo: &str, side: &CompareSide) -> Result<(), String> {
    remove_worktree(&WorktreeRemoval {
        repo: repo.to_string(),
        path: side.path.clone(),
        branch: side.branch.clone(),
        force: true,
    })
}

fn add_side(
    store: &mut WorktreeStore,
    repo: &str,
    side: &CompareSide,
    now: Instant,
) -> Result<(), String> {
    let added = git(
        Path::new(repo),
        &["worktree", "add", "-b", &side.branch, &side.path, "HEAD"],
        SLOW_TIMEOUT,
    );
    if !added.ok {
        return Err(added.error_or(&format!("git could not create {}.", side.path)));
    }
    if let Err(copy) =
        copy_worktree_environment(&mut store.main, repo, &side.path, MAX_COPY_BYTES, now)
    {
        return Err(match discard(repo, side) {
            Ok(()) => copy,
            Err(problem) => format!("{copy} The new worktree could not be removed: {problem}"),
        });
    }
    store.pending.register(&side.path, repo);
    Ok(())
}

/// Makes both worktrees of a comparison from HEAD; when the second fails the first is removed again.
pub fn create_compare_worktrees(
    store: &mut WorktreeStore,
    folder: &str,
    short: &str,
    now: Instant,
) -> Result<[CompareSide; 2], String> {
    if !is_short_id(short) {
        return Err("The compare id is not valid.".to_string());
    }
    let sides = compare_sides(folder, short);
    if let Some(side) = sides.iter().find(|side| Path::new(&side.path).exists()) {
        return Err(format!(
            "The folder {} already exists. Try again.",
            side.path
        ));
    }
    add_side(store, folder, &sides[0], now)?;
    if let Err(error) = add_side(store, folder, &sides[1], now) {
        // Just made, so there is nothing in it to lose.
        let _ = discard(folder, &sides[0]);
        return Err(error);
    }
    Ok(sides)
}

/// What a side holds now. An unreadable worktree counts as holding one file, so it is never removed as empty.
pub fn compare_status(repo: &str, side: &CompareSide) -> SideStatus {
    if !is_own_branch(&side.branch) || !Path::new(&side.path).exists() {
        return SideStatus::default();
    }
    let dirty = git(
        Path::new(&side.path),
        &["status", "--porcelain", "--untracked-files=all"],
        GIT_TIMEOUT,
    );
    let ahead = git(
        Path::new(repo),
        &["rev-list", "--count", &format!("HEAD..{}", side.branch)],
        GIT_TIMEOUT,
    );
    SideStatus {
        exists: true,
        dirty_files: if dirty.ok {
            dirty.stdout.lines().count()
        } else {
            1
        },
        commits: if ahead.ok {
            ahead.stdout.parse().unwrap_or(1)
        } else {
            1
        },
    }
}
