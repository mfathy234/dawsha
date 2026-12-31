//! Dry runs and guarded removal of race worktrees.

use super::{RaceEntry, RaceRecord};
use dawsha_workspace::{remove_worktree_safely, SafeRemoveRequest};
use std::path::{Path, PathBuf};
use std::time::Duration;

const GIT_TIMEOUT: Duration = Duration::from_secs(15);

/// A cleanup row reports the folder and the guarded result of a dry run.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct CleanupRow {
    pub folder: String,
    pub safe: bool,
    pub reason: Option<String>,
}

/// Checks every candidate for dirty or unpushed work without removing anything.
pub fn cleanup_rows(
    repo: &str,
    entries: &[RaceEntry],
    open_folders: &[String],
) -> Result<Vec<CleanupRow>, String> {
    if !entries.iter().any(|entry| entry.kept) {
        return Err("Keep one result before cleaning up the other folders.".into());
    }
    Ok(entries
        .iter()
        .filter(|entry| !entry.kept && !entry.folder.is_empty())
        .map(|entry| inspect_removal(repo, entry, open_folders, true))
        .collect())
}

/// Rechecks each non-kept folder immediately before removing it.
pub fn remove_others(record: &RaceRecord, open_folders: &[String]) -> Vec<CleanupRow> {
    record
        .entries
        .iter()
        .filter(|entry| !entry.kept && !entry.folder.is_empty())
        .map(|entry| inspect_removal(&record.repo, entry, open_folders, false))
        .collect()
}

fn inspect_removal(
    repo: &str,
    entry: &RaceEntry,
    open_folders: &[String],
    dry_run: bool,
) -> CleanupRow {
    let refused = |reason: String| CleanupRow {
        folder: entry.folder.clone(),
        safe: false,
        reason: Some(reason),
    };
    if open_folders
        .iter()
        .any(|folder| holds(&entry.folder, folder))
    {
        return refused("Its session is still open.".into());
    }
    if !local_folder(repo) || !local_folder(&entry.folder) {
        return refused("The project or worktree folder is not local or cannot be opened.".into());
    }
    // The branch stays, so its commits do too; commits that are on no branch count as unsaved.
    let tip = format!("refs/heads/{}", entry.branch);
    let asked = ["rev-parse", "--verify", tip.as_str()];
    let head = match dawsha_git::run_git(Path::new(&entry.folder), &asked, GIT_TIMEOUT) {
        Ok(output) if output.status.success() => {
            String::from_utf8_lossy(&output.stdout).trim().to_string()
        }
        _ => return refused("Could not check which branch this folder uses.".into()),
    };
    if !valid_commit(&head) {
        return refused("Could not check which branch this folder uses.".into());
    }
    let request = SafeRemoveRequest {
        repo: repo.to_string(),
        path: entry.folder.clone(),
        branch: entry.branch.clone(),
        head_sha: Some(head),
        strict: false,
        dry_run,
    };
    match remove_worktree_safely(&request) {
        Ok(()) => CleanupRow {
            folder: entry.folder.clone(),
            safe: true,
            reason: Some(
                if dry_run {
                    "Its branch stays."
                } else {
                    "Removed"
                }
                .into(),
            ),
        },
        Err(reason) => refused(reason),
    }
}

fn local_folder(folder: &str) -> bool {
    let path = Path::new(folder);
    dawsha_core::local_path::is_local(path)
        && dawsha_core::local_path::stays_local(path)
        && path.is_dir()
}

/// Whether `inside` is `folder` or lies in it.
fn holds(folder: &str, inside: &str) -> bool {
    let plain = |path: &str| {
        std::path::absolute(path)
            .map(|path| PathBuf::from(path.to_string_lossy().to_lowercase()))
            .ok()
    };
    plain(folder)
        .zip(plain(inside))
        .is_some_and(|(folder, inside)| inside.starts_with(folder))
}

fn valid_commit(commit: &str) -> bool {
    (40..=64).contains(&commit.len()) && commit.bytes().all(|byte| byte.is_ascii_hexdigit())
}
