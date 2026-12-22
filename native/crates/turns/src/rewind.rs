//! What a rewind needs to know about each file, and copying a checkpoint into another worktree.

use crate::checkpoint_store::{run, under_root, with_temp_index};
use crate::checkpoints::valid_checkpoint_ref;
use crate::git::{git, repo_root, QUICK};
use crate::paths::{normalize_restore_paths, MAX_PATHS};
use std::collections::HashSet;
use std::fs;
use std::path::{Path, PathBuf};
use std::time::UNIX_EPOCH;

const CHUNK: usize = 100;
/// A file written this long after the reply that last touched it was changed by someone else.
const CHANGED_SLACK_MS: i64 = 5000;

/// What the snapshot and the disk say about one file.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct RewindFileInfo {
    /// The path as the caller named it.
    pub path: String,
    /// The snapshot does not hold it, so a rewind deletes it.
    pub is_new: bool,
    /// The file on disk is newer than the reply that last touched it.
    pub changed_since: bool,
}

fn checked_root(folder: &str, session_id: &str, reference: &str) -> Result<PathBuf, String> {
    if !valid_checkpoint_ref(session_id, reference) {
        return Err("Invalid checkpoint.".to_string());
    }
    let root =
        repo_root(folder).ok_or_else(|| "This folder is not a git repository.".to_string())?;
    let exists = git(
        &root,
        &["show-ref", "--verify", "--quiet", reference],
        QUICK,
        true,
    );
    if !exists.ok {
        return Err("Checkpoint no longer exists.".to_string());
    }
    Ok(root)
}

fn modified_ms(path: &Path) -> Option<i64> {
    let modified = fs::symlink_metadata(path).ok()?.modified().ok()?;
    i64::try_from(modified.duration_since(UNIX_EPOCH).ok()?.as_millis()).ok()
}

/// For each `(path, when the last reply touched it)` inside the repository; one outside it is left out.
pub fn rewind_info(
    folder: &str,
    session_id: &str,
    reference: &str,
    files: &[(String, Option<i64>)],
) -> Result<Vec<RewindFileInfo>, String> {
    let root = checked_root(folder, session_id, reference)?;
    let wanted: Vec<(String, String, Option<i64>)> = files
        .iter()
        .take(MAX_PATHS)
        .filter_map(|(path, touched)| {
            let clean = normalize_restore_paths(&root, std::slice::from_ref(path)).ok()?;
            Some((path.clone(), clean.into_iter().next()?, *touched))
        })
        .collect();
    if wanted.is_empty() {
        return Err("No files to check.".to_string());
    }
    let mut args = vec!["ls-tree", "-r", "-z", "--name-only", reference, "--"];
    args.extend(wanted.iter().map(|(_, clean, _)| clean.as_str()));
    let listed = run(&root, &args, None, true)
        .map_err(|error| format!("Could not check the files: {error}"))?;
    let held: HashSet<&str> = listed.split('\0').filter(|part| !part.is_empty()).collect();
    Ok(wanted
        .iter()
        .map(|(original, clean, touched)| RewindFileInfo {
            path: original.clone(),
            is_new: !held.contains(clean.as_str()),
            changed_since: matches!(
                (modified_ms(&root.join(clean)), touched),
                (Some(saved), Some(at)) if saved > at + CHANGED_SLACK_MS
            ),
        })
        .collect())
}

fn same_folder(left: &Path, right: &Path) -> bool {
    match (fs::canonicalize(left), fs::canonicalize(right)) {
        (Ok(left), Ok(right)) => left == right,
        _ => false,
    }
}

fn is_other_worktree(root: &Path, path: &Path) -> bool {
    let listed = git(root, &["worktree", "list", "--porcelain"], QUICK, true);
    listed.ok
        && !same_folder(root, path)
        && listed
            .stdout
            .lines()
            .filter_map(|line| line.strip_prefix("worktree "))
            .any(|entry| same_folder(Path::new(entry), path))
}

/// Splits `diff-tree -z --name-status` output into paths to write and paths to delete.
fn tree_diff(text: &str) -> (Vec<String>, Vec<String>) {
    let parts: Vec<&str> = text.split('\0').filter(|part| !part.is_empty()).collect();
    let (mut write, mut remove) = (Vec::new(), Vec::new());
    for pair in parts.as_chunks::<2>().0 {
        let list = if pair[0].starts_with('D') {
            &mut remove
        } else {
            &mut write
        };
        list.push(pair[1].to_string());
    }
    (write, remove)
}

/// Every path checked against the worktree, in groups the path check accepts.
fn clean_paths(worktree: &Path, paths: &[String]) -> Result<Vec<String>, String> {
    let mut clean = Vec::new();
    for group in paths.chunks(MAX_PATHS) {
        clean.extend(
            normalize_restore_paths(worktree, group)
                .map_err(|_| "The snapshot holds a path that cannot be restored.".to_string())?,
        );
    }
    Ok(clean)
}

/// Makes another worktree of the project match a checkpoint: what differs from its HEAD is written or deleted there.
pub fn apply_checkpoint_to_worktree(
    folder: &str,
    session_id: &str,
    reference: &str,
    worktree: &str,
) -> Result<usize, String> {
    let root = checked_root(folder, session_id, reference)?;
    let target = Path::new(worktree);
    if !is_other_worktree(&root, target) {
        return Err("That is not a worktree of this project.".to_string());
    }
    let failed = |error: String| format!("Could not copy the files: {error}");
    let diff = run(
        target,
        &[
            "diff-tree",
            "-r",
            "-z",
            "--no-renames",
            "--name-status",
            "HEAD",
            reference,
        ],
        None,
        true,
    )
    .map_err(failed)?;
    let (write, remove) = tree_diff(&diff);
    let write = clean_paths(target, &write)?;
    let remove = clean_paths(target, &remove)?;
    if !write.is_empty() {
        with_temp_index(|index| {
            run(target, &["read-tree", reference], Some(index), true)?;
            for group in write.chunks(CHUNK) {
                let mut args = vec!["checkout-index", "--force", "--"];
                args.extend(group.iter().map(String::as_str));
                run(target, &args, Some(index), true)?;
            }
            Ok(())
        })
        .map_err(failed)?;
    }
    for path in &remove {
        if under_root(target, path) {
            if let Err(error) = fs::remove_file(target.join(path)) {
                if error.kind() != std::io::ErrorKind::NotFound {
                    return Err(failed(error.to_string()));
                }
            }
        }
    }
    Ok(write.len() + remove.len())
}
