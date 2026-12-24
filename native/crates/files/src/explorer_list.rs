//! The explorer's project listing and the probe that patches the tree after a watcher batch.

use crate::explorer_ops::{existing_entry, EntryKind, OpError};
use crate::git_run::run_git_plain;
use dawsha_git::{repo_root, QUICK_TIMEOUT};
use dawsha_workspace::project_files;
use std::collections::VecDeque;
use std::fs;
use std::path::Path;

/// The most bytes of paths one listing holds; every file below it can be found.
pub const LIST_MAX_BYTES: usize = 64 * 1024 * 1024;
/// The most git-ignored files one listing returns.
pub const IGNORED_MAX: usize = 2000;
/// The most paths one probe checks.
pub const PROBE_MAX_PATHS: usize = 500;
const CHECK_CHUNK: usize = 120;
const WALK_BUDGET: usize = 50_000;
const SKIPPED: [&str; 17] = [
    ".git",
    "node_modules",
    "dist",
    "build",
    "out",
    "target",
    "bin",
    "obj",
    ".next",
    ".nuxt",
    "coverage",
    "__pycache__",
    ".venv",
    "venv",
    ".gradle",
    ".idea",
    ".cache",
];

/// The project's files: tracked and untracked (plus git-ignored ones when asked), with what did not fit the budget.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ExplorerListing {
    pub files: Vec<String>,
    pub truncated: bool,
    pub repo: bool,
    pub prefix: String,
    pub ignored: Vec<String>,
    pub ignored_more: usize,
}

/// One probed path: its kind on disk now (None when it is gone) and whether git ignores it.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ProbeEntry {
    pub path: String,
    pub kind: Option<EntryKind>,
    pub ignored: bool,
}

fn path_bytes(path: &str) -> usize {
    path.encode_utf16().count() * 2 + 8
}

/// Keeps the paths that fit in the budget; returns the kept ones and how many were left out.
pub fn cap_paths(paths: &[String], max_bytes: usize) -> (Vec<String>, usize) {
    let mut bytes = 0usize;
    for (at, path) in paths.iter().enumerate() {
        bytes += path_bytes(path);
        if bytes > max_bytes {
            return (paths[..at].to_vec(), paths.len() - at);
        }
    }
    (paths.to_vec(), 0)
}

fn skipped(path: &str) -> bool {
    path.split('/').any(|part| SKIPPED.contains(&part))
}

fn walk_ignored(folder: &Path, dir: &str, out: &mut Vec<String>, limit: usize) -> usize {
    let mut pending = VecDeque::from([dir.to_string()]);
    let mut seen = 0usize;
    while let Some(current) = pending.pop_front() {
        let Ok(entries) = fs::read_dir(folder.join(&current)) else {
            continue;
        };
        for entry in entries.flatten() {
            let name = entry.file_name().to_string_lossy().into_owned();
            let path = format!("{current}/{name}");
            let Ok(kind) = entry.file_type() else {
                continue;
            };
            if kind.is_dir() {
                if !SKIPPED.contains(&name.as_str()) {
                    pending.push_back(path);
                }
            } else if kind.is_file() {
                seen += 1;
                if out.len() < limit {
                    out.push(path);
                }
                if seen >= WALK_BUDGET {
                    return seen;
                }
            }
        }
    }
    seen
}

fn git_lines(folder: &Path, args: &[&str]) -> Option<Vec<String>> {
    let run = run_git_plain(folder, args, QUICK_TIMEOUT).ok()?;
    if !run.succeeded() {
        return None;
    }
    let text = String::from_utf8_lossy(&run.stdout).into_owned();
    Some(
        text.split('\0')
            .filter(|entry| !entry.is_empty())
            .map(str::to_string)
            .collect(),
    )
}

/// The git-ignored files under the project's prefix, from git's own list; folders git collapses are walked with limits.
fn ignored_files(root: &Path, scope: &str) -> (Vec<String>, usize) {
    let target = if scope.is_empty() { "." } else { scope };
    let Some(listed) = git_lines(
        root,
        &[
            "ls-files",
            "-z",
            "-o",
            "-i",
            "--exclude-standard",
            "--directory",
            "--",
            target,
        ],
    ) else {
        return (Vec::new(), 0);
    };
    let mut files = Vec::new();
    let mut total = 0usize;
    for entry in listed {
        if let Some(dir) = entry.strip_suffix('/') {
            if !skipped(dir) {
                total += walk_ignored(root, dir, &mut files, IGNORED_MAX);
            }
        } else if !skipped(&entry) {
            total += 1;
            if files.len() < IGNORED_MAX {
                files.push(entry);
            }
        }
    }
    let more = total.saturating_sub(files.len());
    (files, more)
}

/// Lists the project's files; with `show_ignored` and a repository, the git-ignored files too.
pub fn list_project(folder: &str, show_ignored: bool) -> Result<ExplorerListing, String> {
    let base = project_files(folder)?;
    let (files, dropped) = cap_paths(&base.files, LIST_MAX_BYTES);
    let mut ignored = Vec::new();
    let mut ignored_more = 0usize;
    if show_ignored && base.repo {
        if let Some(root) = repo_root(folder) {
            let (found, more) = ignored_files(Path::new(&root), &base.prefix);
            let own: std::collections::HashSet<&String> = base.files.iter().collect();
            let mut extra: Vec<String> = found
                .into_iter()
                .filter(|path| !own.contains(path))
                .collect();
            extra.sort();
            ignored = extra;
            ignored_more = more;
        }
    }
    let used: usize = files.iter().map(|path| path_bytes(path)).sum();
    let (kept_ignored, ignored_dropped) = cap_paths(&ignored, LIST_MAX_BYTES.saturating_sub(used));
    Ok(ExplorerListing {
        files,
        truncated: base.truncated || dropped > 0,
        repo: base.repo,
        prefix: base.prefix,
        ignored: kept_ignored,
        ignored_more: ignored_more + ignored_dropped,
    })
}

fn ignored_set(folder: &Path, paths: &[String]) -> std::collections::HashSet<String> {
    let mut hidden = std::collections::HashSet::new();
    for chunk in paths.chunks(CHECK_CHUNK) {
        let mut args = vec!["check-ignore", "--"];
        args.extend(chunk.iter().map(String::as_str));
        let Ok(run) = run_git_plain(folder, &args, QUICK_TIMEOUT) else {
            continue;
        };
        for line in String::from_utf8_lossy(&run.stdout).lines() {
            if !line.is_empty() && !line.starts_with('"') {
                hidden.insert(line.trim_end_matches('\r').to_string());
            }
        }
    }
    hidden
}

/// What each project-relative path is on disk now, and whether git ignores it. Refuses a request over the probe limit.
pub fn probe_paths(folder: &str, paths: &[String]) -> Result<Vec<ProbeEntry>, String> {
    if paths.len() > PROBE_MAX_PATHS {
        return Err("Invalid request.".to_string());
    }
    let mut found = Vec::with_capacity(paths.len());
    for path in paths {
        match existing_entry(folder, path) {
            Ok((_, kind)) => found.push(ProbeEntry {
                path: path.clone(),
                kind: Some(kind),
                ignored: false,
            }),
            Err(OpError::Missing(_)) | Err(OpError::Io(_)) => found.push(ProbeEntry {
                path: path.clone(),
                kind: None,
                ignored: false,
            }),
            Err(OpError::Refused(_)) => {}
        }
    }
    let present: Vec<String> = found
        .iter()
        .filter(|entry| entry.kind.is_some())
        .map(|entry| entry.path.clone())
        .collect();
    if !present.is_empty() && repo_root(folder).is_some() {
        let hidden = ignored_set(Path::new(folder), &present);
        for entry in &mut found {
            entry.ignored = hidden.contains(&entry.path);
        }
    }
    Ok(found)
}
