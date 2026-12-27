//! Repository root, HEAD presence and the working-tree status the session views show.

use crate::process::{run_git, QUICK_TIMEOUT};
use crate::status::{
    parse_numstat_z, parse_status_v2, with_counts, GitFileEntry, GitStatusInfo, RepoStatus,
};
use std::collections::HashMap;
use std::fs;
use std::path::{Path, PathBuf};
use std::sync::{LazyLock, Mutex, PoisonError};
use std::time::SystemTime;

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

/// An untracked file as it was when its lines were counted; no count for one that is not shown as text.
#[derive(Clone, Copy)]
struct Counted {
    size: u64,
    modified: SystemTime,
    lines: Option<u64>,
}

type Counts = HashMap<PathBuf, Counted>;

/// The counts of each repository's untracked files. The status is read every few seconds, and a folder of
/// pictures or reports must not be read whole each time.
static COUNTED: LazyLock<Mutex<HashMap<String, Counts>>> = LazyLock::new(Mutex::default);

/// The line count of one file, read only when its size or time changed since `known`.
fn counted(path: &Path, known: &Counts) -> Option<Counted> {
    let info = fs::metadata(path).ok()?;
    let (size, modified) = (info.len(), info.modified().ok()?);
    if let Some(same) = known
        .get(path)
        .filter(|held| held.size == size && held.modified == modified)
    {
        return Some(*same);
    }
    Some(Counted {
        size,
        modified,
        lines: read_text_file(path).map(|text| line_count(&text)),
    })
}

fn count_untracked(root: &str, files: Vec<GitFileEntry>) -> Vec<GitFileEntry> {
    let known = COUNTED
        .lock()
        .unwrap_or_else(PoisonError::into_inner)
        .get(root)
        .cloned()
        .unwrap_or_default();
    // Only the files still listed are kept, so the memory follows the repository.
    let mut kept = Counts::new();
    let files = files
        .into_iter()
        .map(|file| {
            if !file.untracked {
                return file;
            }
            let path = Path::new(root).join(&file.path);
            let Some(count) = counted(&path, &known) else {
                return file;
            };
            kept.insert(path, count);
            match count.lines {
                Some(lines) => GitFileEntry {
                    added: Some(lines),
                    removed: Some(0),
                    ..file
                },
                None => file,
            }
        })
        .collect();
    COUNTED
        .lock()
        .unwrap_or_else(PoisonError::into_inner)
        .insert(root.to_string(), kept);
    files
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

#[cfg(test)]
mod tests {
    use super::{counted, Counts};

    #[test]
    fn an_untracked_file_is_read_again_only_when_it_changes() {
        let path = std::env::temp_dir().join(format!("dawsha-counted-{}.txt", std::process::id()));
        std::fs::write(&path, "one\ntwo\n").expect("write");
        let mut first = counted(&path, &Counts::new()).expect("counted");
        assert_eq!(first.lines, Some(2));
        // A count no reading could give shows the file was not opened again.
        first.lines = Some(99);
        let known = Counts::from([(path.clone(), first)]);
        assert_eq!(counted(&path, &known).expect("kept").lines, Some(99));
        std::fs::write(&path, "one\ntwo\nthree\n").expect("write");
        assert_eq!(counted(&path, &known).expect("read").lines, Some(3));
        std::fs::remove_file(&path).expect("remove");
    }
}
