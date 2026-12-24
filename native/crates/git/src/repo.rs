//! Repository root, HEAD presence and the working-tree status the session views show.

use crate::process::{run_git, QUICK_TIMEOUT};
use crate::status::{
    parse_numstat_z, parse_status_v2, with_counts, GitFileEntry, GitStatusInfo, RepoStatus,
};
use std::fs;
use std::path::Path;

pub(crate) const NOT_A_REPO: &str = "This folder is not a git repository.";

/// Why a repository status read failed.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum RepoStatusError {
    /// The folder is outside a Git repository.
    NotRepository,
    /// Git could not read status for another reason.
    Failed(String),
}
const MAX_TEXT_BYTES: u64 = 1024 * 1024;

fn stdout_text(output: &std::process::Output) -> String {
    String::from_utf8_lossy(&output.stdout).trim().to_string()
}

/// The top folder of the repository that holds `folder`, as git reports it; None outside a repository.
pub fn repo_root(folder: &str) -> Option<String> {
    if folder.is_empty() {
        return None;
    }
    let output = run_git(
        Path::new(folder),
        &["rev-parse", "--show-toplevel"],
        QUICK_TIMEOUT,
    )
    .ok()?;
    let root = stdout_text(&output);
    (!root.is_empty()).then_some(root)
}

/// Whether the repository at `root` has a commit to compare against.
pub fn has_head<P: AsRef<Path>>(root: P) -> bool {
    run_git(
        root.as_ref(),
        &["rev-parse", "--verify", "-q", "HEAD"],
        QUICK_TIMEOUT,
    )
    .is_ok()
}

/// A text file's content when it is a regular file under 1 MB, valid UTF-8 and without NUL bytes; None otherwise.
pub(crate) fn read_text_file(path: &Path) -> Option<String> {
    let info = fs::metadata(path).ok()?;
    if !info.is_file() || info.len() > MAX_TEXT_BYTES {
        return None;
    }
    let bytes = fs::read(path).ok()?;
    if bytes.contains(&0) {
        return None;
    }
    String::from_utf8(bytes).ok()
}

/// The number of lines in a text, counting a final line without a newline.
fn line_count(text: &str) -> u64 {
    if text.is_empty() {
        return 0;
    }
    let newlines = u64::try_from(text.matches('\n').count()).unwrap_or(u64::MAX);
    if text.ends_with('\n') {
        newlines
    } else {
        newlines.saturating_add(1)
    }
}

fn count_untracked(root: &str, files: Vec<GitFileEntry>) -> Vec<GitFileEntry> {
    files
        .into_iter()
        .map(|file| {
            if !file.untracked {
                return file;
            }
            match read_text_file(&Path::new(root).join(&file.path)) {
                Some(text) => GitFileEntry {
                    added: Some(line_count(&text)),
                    removed: Some(0),
                    ..file
                },
                None => file,
            }
        })
        .collect()
}

/// The branch, upstream, changed files and their line counts for the repository that holds `folder`.
pub fn repo_status(folder: &str) -> Result<RepoStatus, String> {
    repo_status_typed(folder).map_err(|error| match error {
        RepoStatusError::NotRepository => NOT_A_REPO.to_string(),
        RepoStatusError::Failed(message) => message,
    })
}

/// Reads a repository status with a distinct result for folders outside a Git repository.
pub fn repo_status_typed(folder: &str) -> Result<RepoStatus, RepoStatusError> {
    let root = repo_root(folder).ok_or(RepoStatusError::NotRepository)?;
    let status = run_git(
        Path::new(&root),
        &[
            "status",
            "--porcelain=v2",
            "-z",
            "--branch",
            "--untracked-files=all",
        ],
        QUICK_TIMEOUT,
    )
    .map_err(RepoStatusError::Failed)?;
    let info = parse_status_v2(&String::from_utf8_lossy(&status.stdout));
    let base: [&str; 2] = if has_head(&root) {
        ["diff", "HEAD"]
    } else {
        ["diff", "--cached"]
    };
    let counts = run_git(
        Path::new(&root),
        &[base[0], base[1], "--numstat", "-z"],
        QUICK_TIMEOUT,
    )
    .map(|output| parse_numstat_z(&String::from_utf8_lossy(&output.stdout)))
    .unwrap_or_default();
    let files = count_untracked(&root, with_counts(info.files, &counts));
    Ok(RepoStatus {
        root,
        info: GitStatusInfo { files, ..info },
    })
}
