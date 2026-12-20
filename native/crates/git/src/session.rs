//! What a coding session changed: its starting point is recorded when it starts, and its status is the changes since.

use crate::process::{run_git, QUICK_TIMEOUT};
use crate::repo::{has_head, repo_root, repo_status, NOT_A_REPO};
use crate::status::{parse_numstat_z, GitFileEntry, GitStatusInfo, NumstatEntry, RepoStatus};
use serde_json::Value;
use std::collections::{HashMap, HashSet};
use std::path::Path;
use std::time::{SystemTime, UNIX_EPOCH};

/// The most untracked paths a baseline keeps; a session in a huge folder is recorded with the first ones.
pub const MAX_BASELINE_UNTRACKED: usize = 2_000;
const NO_STARTING_POINT: &str = "This session has no starting point recorded.";
const MIN_REF_LENGTH: usize = 7;
const MAX_REF_LENGTH: usize = 64;

/// The repository as it was when a session started: a commit holding the tracked files' state (from `git stash create`,
/// or HEAD when the tree was clean), the start time in milliseconds, and the untracked files that existed then.
#[derive(Debug, Clone, PartialEq)]
pub struct SessionBaseline {
    pub reference: Option<String>,
    pub at: f64,
    pub untracked: Vec<String>,
}

/// The changes a session made, against its baseline. `fell_back` is set when the baseline commit is gone and every
/// change is listed instead.
#[derive(Debug, Clone, PartialEq)]
pub struct SessionStatus {
    pub status: RepoStatus,
    pub since: f64,
    pub fell_back: bool,
}

fn now_ms() -> f64 {
    SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .map_or(0.0, |elapsed| elapsed.as_secs_f64() * 1000.0)
}

fn is_ref(text: &str) -> bool {
    (MIN_REF_LENGTH..=MAX_REF_LENGTH).contains(&text.len())
        && text
            .bytes()
            .all(|byte| byte.is_ascii_digit() || (b'a'..=b'f').contains(&byte))
}

/// Checks a baseline that came from the renderer: a short commit id or none, a finite start time, and text-only untracked paths.
pub fn sanitize_baseline(value: &Value) -> Option<SessionBaseline> {
    let object = value.as_object()?;
    let reference = object
        .get("ref")
        .and_then(Value::as_str)
        .filter(|text| is_ref(text))
        .map(str::to_string);
    let at = object.get("at").and_then(Value::as_f64)?;
    let untracked = object
        .get("untracked")
        .and_then(Value::as_array)
        .map(|items| {
            items
                .iter()
                .filter_map(Value::as_str)
                .take(MAX_BASELINE_UNTRACKED)
                .map(str::to_string)
                .collect()
        })
        .unwrap_or_default();
    Some(SessionBaseline {
        reference,
        at,
        untracked,
    })
}

fn stdout_text(output: &std::process::Output) -> Option<String> {
    let text = String::from_utf8_lossy(&output.stdout).trim().to_string();
    (!text.is_empty()).then_some(text)
}

/// Records the repository state for a session that is starting, without touching the working tree or the stash list.
pub fn session_baseline(folder: &str) -> Result<SessionBaseline, String> {
    let root = repo_root(folder).ok_or_else(|| NOT_A_REPO.to_string())?;
    let root_path = Path::new(&root);
    let stashed = run_git(root_path, &["stash", "create"], QUICK_TIMEOUT)
        .ok()
        .and_then(|output| stdout_text(&output));
    let reference = match stashed {
        Some(reference) => Some(reference),
        None if has_head(&root) => run_git(root_path, &["rev-parse", "HEAD"], QUICK_TIMEOUT)
            .ok()
            .and_then(|output| stdout_text(&output)),
        None => None,
    };
    let untracked = run_git(
        root_path,
        &["ls-files", "-z", "-o", "--exclude-standard"],
        QUICK_TIMEOUT,
    )
    .map(|output| {
        String::from_utf8_lossy(&output.stdout)
            .split('\0')
            .filter(|entry| !entry.is_empty())
            .take(MAX_BASELINE_UNTRACKED)
            .map(str::to_string)
            .collect()
    })
    .unwrap_or_default();
    Ok(SessionBaseline {
        reference,
        at: now_ms(),
        untracked,
    })
}

fn commit_exists(root: &str, reference: &str) -> bool {
    run_git(
        Path::new(root),
        &["cat-file", "-e", &format!("{reference}^{{commit}}")],
        QUICK_TIMEOUT,
    )
    .is_ok()
}

fn modified_ms(path: &Path) -> Option<f64> {
    let modified = std::fs::metadata(path).ok()?.modified().ok()?;
    modified
        .duration_since(UNIX_EPOCH)
        .ok()
        .map(|elapsed| elapsed.as_secs_f64() * 1000.0)
}

fn untracked_since(root: &str, file: &GitFileEntry, known: &HashSet<&str>, at: f64) -> bool {
    if !known.contains(file.path.as_str()) {
        return true;
    }
    modified_ms(&Path::new(root).join(&file.path)).is_some_and(|mtime| mtime > at)
}

fn diff_counts(root: &str, reference: &str) -> HashMap<String, NumstatEntry> {
    run_git(
        Path::new(root),
        &["diff", reference, "--numstat", "-z", "-M"],
        QUICK_TIMEOUT,
    )
    .map(|output| parse_numstat_z(&String::from_utf8_lossy(&output.stdout)))
    .unwrap_or_default()
    .into_iter()
    .map(|entry| (entry.path.clone(), entry))
    .collect()
}

fn session_files(
    root: &str,
    files: &[GitFileEntry],
    counts: &HashMap<String, NumstatEntry>,
    baseline: &SessionBaseline,
) -> Vec<GitFileEntry> {
    let known: HashSet<&str> = baseline.untracked.iter().map(String::as_str).collect();
    let mut kept = Vec::new();
    for file in files {
        if file.untracked {
            if untracked_since(root, file, &known, baseline.at) {
                kept.push(file.clone());
            }
            continue;
        }
        if let Some(count) = counts.get(&file.path) {
            kept.push(GitFileEntry {
                added: count.added,
                removed: count.removed,
                ..file.clone()
            });
        }
    }
    kept
}

/// The uncommitted files a session changed: tracked files that differ from its baseline, and untracked files that are new
/// or were edited since it started. When the baseline commit is gone, every change is listed and `fell_back` is set.
pub fn session_status(folder: &str, baseline: &Value) -> Result<SessionStatus, String> {
    let current = repo_status(folder)?;
    let baseline = sanitize_baseline(baseline).ok_or_else(|| NO_STARTING_POINT.to_string())?;
    let root = current.root.clone();
    let reference = match baseline.reference.as_deref() {
        Some(reference) if commit_exists(&root, reference) => reference,
        _ => {
            return Ok(SessionStatus {
                status: current,
                since: baseline.at,
                fell_back: true,
            })
        }
    };
    let counts = diff_counts(&root, reference);
    let files = session_files(&root, &current.info.files, &counts, &baseline);
    Ok(SessionStatus {
        status: RepoStatus {
            root,
            info: GitStatusInfo {
                files,
                ..current.info
            },
        },
        since: baseline.at,
        fell_back: false,
    })
}
