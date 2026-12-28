//! Removes a session's worktree after its work is merged: refuses dirty folders, unpushed commits and anything that is not a linked worktree of the project.

use crate::worktree_git::{git, is_full_sha, GIT_TIMEOUT, SLOW_TIMEOUT};
use crate::worktree_ignored::ignored_data;
use crate::worktree_links::detach_links;
use crate::worktree_list::{parse_worktree_list, ListedWorktree};
use crate::worktree_paths::{canonical_path, same_path_text};
use crate::worktree_plural::plural;
use std::fs;
use std::io;
use std::path::{Path, PathBuf};
use std::thread;
use std::time::Duration;

const RETRIES: u64 = 6;
const RETRY_MS: u64 = 500;
const SHOWN_IGNORED: usize = 3;

/// The worktree a session asks to remove, with what the removal must prove first.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct SafeRemoveRequest {
    pub repo: String,
    pub path: String,
    pub branch: String,
    /// The pull request head the branch was merged at, when known: commits on it count as pushed.
    pub head_sha: Option<String>,
    /// Refuse every unpushed commit, even ones the pull request does not list.
    pub strict: bool,
    /// Check only; remove nothing.
    pub dry_run: bool,
}

fn count_lines(text: &str) -> usize {
    text.lines().filter(|line| !line.trim().is_empty()).count()
}

fn unpushed_commits(path: &Path, head_sha: Option<&str>, strict: bool) -> usize {
    if let Some(sha) = head_sha.filter(|sha| is_full_sha(sha)) {
        if git(
            path,
            &["merge-base", "--is-ancestor", "HEAD", sha],
            GIT_TIMEOUT,
        )
        .ok
        {
            return 0;
        }
    }
    if strict {
        return 1;
    }
    let ahead = git(
        path,
        &["rev-list", "--count", "HEAD", "--not", "--remotes"],
        GIT_TIMEOUT,
    );
    if ahead.ok {
        ahead.stdout.parse::<usize>().unwrap_or(1)
    } else {
        1
    }
}

fn remove_once(repo: &Path, tree: &Path) -> crate::worktree_git::GitRun {
    let target = tree.to_string_lossy().into_owned();
    git(repo, &["worktree", "remove", &target], SLOW_TIMEOUT)
}

/// Removes an empty folder git left behind, or the Windows-held one, with a bounded retry. Never recursive.
fn remove_empty_folder(path: &Path) -> bool {
    for attempt in 1..=RETRIES {
        match try_remove_empty(path) {
            Ok(done) => return done,
            Err(error) if error.kind() == io::ErrorKind::NotFound => return true,
            Err(_) => thread::sleep(Duration::from_millis(RETRY_MS * attempt)),
        }
    }
    !path.exists()
}

fn try_remove_empty(path: &Path) -> io::Result<bool> {
    if fs::read_dir(path)?.next().is_some() {
        return Ok(false);
    }
    fs::remove_dir(path)?;
    Ok(true)
}

/// `git worktree remove`, retried while Windows still holds the folder. Returns whether the folder is gone, and git's message.
fn remove_with_retry(repo: &Path, tree: &Path) -> (bool, String) {
    let mut result = remove_once(repo, tree);
    let mut attempt = 1;
    while !result.ok && tree.exists() && attempt < RETRIES {
        if result
            .message
            .to_lowercase()
            .contains("is not a working tree")
        {
            return (remove_empty_folder(tree), result.message);
        }
        thread::sleep(Duration::from_millis(RETRY_MS * attempt));
        result = remove_once(repo, tree);
        attempt += 1;
    }
    (result.ok, result.message)
}

fn ignored_summary(names: &[String], total: usize) -> String {
    let shown = names
        .iter()
        .take(SHOWN_IGNORED)
        .cloned()
        .collect::<Vec<_>>()
        .join(", ");
    let more = if total > SHOWN_IGNORED { ", ..." } else { "" };
    format!("{shown}{more}")
}

/// The reason a worktree must be kept, checked in the order the user sees them, or None when its folder is clean.
fn keep_reason(tree: &Path, repo: &Path, head_sha: Option<&str>, strict: bool) -> Option<String> {
    let status = git(
        tree,
        &["status", "--porcelain", "--untracked-files=normal"],
        GIT_TIMEOUT,
    );
    if !status.ok {
        return Some("Could not check the worktree for changes, so it was kept.".to_string());
    }
    let changes = count_lines(&status.stdout);
    if changes > 0 {
        return Some(format!(
            "The worktree has {}, so it was kept.",
            plural(changes, "uncommitted change", "uncommitted changes")
        ));
    }
    let Some(ignored) = ignored_data(tree, repo) else {
        return Some("Could not check the worktree for ignored files, so it was kept.".to_string());
    };
    if !ignored.is_empty() {
        return Some(format!(
            "The worktree has {} that git does not track ({}), so it was kept.",
            plural(ignored.len(), "ignored file", "ignored files"),
            ignored_summary(&ignored, ignored.len())
        ));
    }
    let unpushed = unpushed_commits(tree, head_sha, strict);
    (unpushed > 0).then(|| {
        format!(
            "The worktree has {} that are not on any remote, so it was kept.",
            plural(unpushed, "commit", "commits")
        )
    })
}

fn find_linked_tree(trees: &[ListedWorktree], path: &str) -> Option<ListedWorktree> {
    let wanted = canonical_path(Path::new(path))
        .to_string_lossy()
        .into_owned();
    let matches = |listed: &str| {
        same_path_text(listed, path)
            || same_path_text(
                &canonical_path(Path::new(listed)).to_string_lossy(),
                &wanted,
            )
    };
    let found = trees.iter().find(|tree| matches(&tree.path))?;
    let main = trees.first().map_or("", |tree| tree.path.as_str());
    (!matches(main)).then(|| found.clone())
}

/// Removes a session's worktree. It refuses when the folder has uncommitted changes, ignored data git does not track or
/// commits on no remote, and it unlinks every junction first so no file outside the worktree can be deleted.
pub fn remove_worktree_safely(request: &SafeRemoveRequest) -> Result<(), String> {
    if request.repo.is_empty() || request.path.is_empty() {
        return Err("There is no worktree to remove.".to_string());
    }
    let repo = Path::new(&request.repo);
    let listed = git(
        repo,
        &["worktree", "list", "--porcelain", "-z"],
        GIT_TIMEOUT,
    );
    if !listed.ok {
        return Err("This project is not a git repository.".to_string());
    }
    let trees = parse_worktree_list(&listed.stdout);
    let Some(tree) = find_linked_tree(&trees, &request.path) else {
        return Err(
            "That folder is not a linked worktree of this project, so it was left alone."
                .to_string(),
        );
    };
    let tree_path = PathBuf::from(&tree.path);
    if !tree_path.exists() {
        git(repo, &["worktree", "prune"], GIT_TIMEOUT);
        return Ok(());
    }
    ensure_plain_folder(&tree_path)?;
    let main = trees
        .first()
        .map_or(request.repo.as_str(), |main| main.path.as_str());
    if let Some(reason) = keep_reason(
        &tree_path,
        Path::new(main),
        request.head_sha.as_deref(),
        request.strict,
    ) {
        return Err(reason);
    }
    if request.dry_run {
        return Ok(());
    }
    if let Some(unsafe_reason) = detach_links(&tree_path) {
        return Err(unsafe_reason);
    }
    let (removed, message) = remove_with_retry(repo, &tree_path);
    git(repo, &["worktree", "prune"], GIT_TIMEOUT);
    if !removed && tree_path.exists() {
        let first_line = message.lines().next().unwrap_or("");
        return Err(format!("git could not remove the worktree: {first_line}"));
    }
    Ok(())
}

/// Refuses a path that is not a real folder (a file, a link or a junction), so only plain worktree folders are deleted.
fn ensure_plain_folder(tree_path: &Path) -> Result<(), String> {
    match fs::symlink_metadata(tree_path) {
        Ok(info) if info.is_dir() && !info.file_type().is_symlink() => Ok(()),
        _ => {
            let shown = std::path::absolute(tree_path).unwrap_or_else(|_| tree_path.to_path_buf());
            Err(format!(
                "{} is not a plain folder, so it was left alone.",
                shown.display()
            ))
        }
    }
}
