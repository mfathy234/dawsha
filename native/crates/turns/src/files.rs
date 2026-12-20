//! The files a reply touched: when each was last saved, and how each differs from the reply's checkpoint.

use crate::checkpoints::valid_checkpoint_ref;
use crate::git::{git, repo_root, QUICK};
use crate::paths::{normalize_restore_paths, MAX_PATHS};
use std::collections::BTreeMap;
use std::fs;
use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicU64, Ordering};
use std::time::{Duration, SystemTime, UNIX_EPOCH};

const DIFF_TIMEOUT: Duration = Duration::from_secs(15);
const MAX_TEXT_BYTES: u64 = 1024 * 1024;
static TEMP_COUNTER: AtomicU64 = AtomicU64::new(0);

/// A file's repository path and last-saved time; the time is None when the file is gone.
#[derive(Debug, Clone, PartialEq)]
pub struct TurnFileInfo {
    pub rel: String,
    pub mtime_ms: Option<f64>,
}

/// The diff of one file against its checkpoint.
#[derive(Debug, Clone, PartialEq)]
pub struct TurnFileDiff {
    /// A unified diff, or empty when there is nothing to show.
    pub text: String,
    pub mtime_ms: Option<f64>,
    /// True when the reply created the file and it has since been deleted.
    pub gone: bool,
}

struct Stat {
    mtime_ms: f64,
    link: bool,
}

fn millis(time: SystemTime) -> f64 {
    time.duration_since(UNIX_EPOCH)
        .map_or(0.0, |span| span.as_secs_f64() * 1000.0)
}

fn modified(full: &Path) -> Option<Stat> {
    let info = fs::symlink_metadata(full).ok()?;
    let mtime_ms = millis(info.modified().ok()?);
    Some(Stat {
        mtime_ms,
        link: info.file_type().is_symlink(),
    })
}

/// The file as text, or None when it is missing, too large, binary or not UTF-8.
fn read_text(full: &Path) -> Option<String> {
    let info = fs::metadata(full).ok()?;
    if !info.is_file() || info.len() > MAX_TEXT_BYTES {
        return None;
    }
    let bytes = fs::read(full).ok()?;
    if bytes.contains(&0) {
        return None;
    }
    String::from_utf8(bytes).ok()
}

/// The lines of `text` as a diff body, without the final empty line a trailing newline leaves.
fn body_lines(text: &str) -> Vec<&str> {
    let mut lines: Vec<&str> = text.split('\n').collect();
    if lines.last() == Some(&"") {
        lines.pop();
    }
    lines
}

/// A diff that shows the whole file as added.
pub fn as_added_diff(path: &str, text: &str) -> String {
    let lines = body_lines(text);
    let mut out = vec![
        "--- /dev/null".to_string(),
        format!("+++ b/{path}"),
        format!("@@ -0,0 +1,{} @@", lines.len()),
    ];
    out.extend(lines.iter().map(|line| format!("+{line}")));
    out.join("\n")
}

/// A diff that shows the whole file as removed.
pub fn as_removed_diff(path: &str, text: &str) -> String {
    let lines = body_lines(text);
    let mut out = vec![
        format!("--- a/{path}"),
        "+++ /dev/null".to_string(),
        format!("@@ -1,{} +0,0 @@", lines.len()),
    ];
    out.extend(lines.iter().map(|line| format!("-{line}")));
    out.join("\n")
}

/// A unified diff between two texts, made by git from two temporary files.
fn between_texts(root: &Path, before: &str, full: &Path) -> Result<String, String> {
    let dir = temp_dir_for_diff()?;
    let old = dir.join("before");
    let result = fs::write(&old, before)
        .map_err(|error| error.to_string())
        .map(|()| {
            git(
                root,
                &[
                    "diff",
                    "--no-index",
                    "--no-color",
                    "-U3",
                    "--",
                    &old.to_string_lossy(),
                    &full.to_string_lossy(),
                ],
                DIFF_TIMEOUT,
                false,
            )
            .stdout
        });
    let _ = fs::remove_dir_all(&dir);
    result
}

fn temp_dir_for_diff() -> Result<PathBuf, String> {
    let counter = TEMP_COUNTER.fetch_add(1, Ordering::SeqCst);
    let dir = std::env::temp_dir().join(format!("dawsha-turn-{}-{counter}", std::process::id()));
    fs::create_dir_all(&dir).map_err(|error| error.to_string())?;
    Ok(dir)
}

fn held_text(root: &Path, reference: &str, file: &str) -> Option<String> {
    let outcome = git(root, &["show", &format!("{reference}:{file}")], QUICK, true);
    outcome.ok.then_some(outcome.stdout)
}

/// One file as the reply's checkpoint held it, compared with the file now.
pub fn turn_file_diff(
    folder: &str,
    session_id: &str,
    reference: &str,
    path: &str,
) -> Result<TurnFileDiff, String> {
    if !valid_checkpoint_ref(session_id, reference) {
        return Err("Invalid checkpoint.".to_string());
    }
    let root =
        repo_root(folder).ok_or_else(|| "This folder is not a git repository.".to_string())?;
    let file = normalize_restore_paths(&root, &[path.to_string()])?.remove(0);
    if !git(
        &root,
        &["show-ref", "--verify", "--quiet", reference],
        QUICK,
        true,
    )
    .ok
    {
        return Err("Checkpoint no longer exists.".to_string());
    }
    let full = root.join(&file);
    let info = modified(&full);
    let mtime_ms = info.as_ref().map(|stat| stat.mtime_ms);
    if info.as_ref().is_some_and(|stat| stat.link) {
        return Ok(TurnFileDiff {
            text: String::new(),
            mtime_ms,
            gone: false,
        });
    }
    let now = info.as_ref().and_then(|_| read_text(&full));
    let held = held_text(&root, reference, &file);
    let diff = |text: String, gone: bool| {
        Ok(TurnFileDiff {
            text,
            mtime_ms,
            gone,
        })
    };
    match (held, info.is_some(), now) {
        (None, _, now) => diff(
            now.map(|text| as_added_diff(&file, &text))
                .unwrap_or_default(),
            false,
        ),
        (Some(old), false, _) => diff(as_removed_diff(&file, &old), true),
        (Some(_), true, None) => diff(String::new(), false),
        (Some(old), true, Some(_)) => diff(between_texts(&root, &old, &full)?, false),
    }
}

/// Each path as a repository path with its last-saved time. Paths outside the repository are left out.
pub fn inspect_files(folder: &str, paths: &[String]) -> BTreeMap<String, TurnFileInfo> {
    let mut out = BTreeMap::new();
    let Some(root) = repo_root(folder) else {
        return out;
    };
    for path in paths.iter().take(MAX_PATHS) {
        let Ok(clean) = normalize_restore_paths(&root, std::slice::from_ref(path)) else {
            continue;
        };
        let rel = clean[0].clone();
        let mtime_ms = modified(&root.join(&rel)).map(|stat| stat.mtime_ms);
        out.insert(path.clone(), TurnFileInfo { rel, mtime_ms });
    }
    out
}
