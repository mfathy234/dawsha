//! The local history requests the Files editor makes: list saved and committed versions, read one, and keep a snapshot.

use super::caps::HistorySource;
use super::store::{HistoryStore, RecordOptions};
use dawsha_git::{repo_root, run_git, QUICK_TIMEOUT};
use dawsha_workspace::resolve_project_file;
use std::path::Path;

const GIT_PREFIX: &str = "git:";
const GIT_LIMIT: &str = "-n20";

/// One version of a file the editor can show: a saved one or a commit that touched the file.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct HistoryVersion {
    pub id: String,
    pub at: u64,
    pub source: HistorySource,
    pub by: Option<String>,
    pub label: Option<String>,
    pub size: usize,
}

/// The project-relative path of a file the history requests may touch; refused like any project file when it is not one.
pub fn history_target(folder: &str, path: &str) -> Result<String, String> {
    resolve_project_file(folder, path)
        .map(|target| target.rel)
        .map_err(|error| error.message)
}

fn is_commit_hash(hash: &str) -> bool {
    (7..=40).contains(&hash.len())
        && hash
            .bytes()
            .all(|byte| byte.is_ascii_digit() || (b'a'..=b'f').contains(&byte))
}

fn git_versions(folder: &str, rel: &str) -> Vec<HistoryVersion> {
    if repo_root(folder).is_none() {
        return Vec::new();
    }
    let Ok(output) = run_git(
        Path::new(folder),
        &[
            "log",
            GIT_LIMIT,
            "--format=%h%x1f%ct%x1f%an%x1f%s",
            "--",
            rel,
        ],
        QUICK_TIMEOUT,
    ) else {
        return Vec::new();
    };
    if !output.status.success() {
        return Vec::new();
    }
    String::from_utf8_lossy(&output.stdout)
        .lines()
        .filter(|line| !line.is_empty())
        .filter_map(|line| {
            let fields: Vec<&str> = line.splitn(4, '\x1f').collect();
            let [hash, at, by, subject] = fields.as_slice() else {
                return None;
            };
            Some(HistoryVersion {
                id: format!("{GIT_PREFIX}{hash}"),
                at: at.parse::<u64>().unwrap_or(0).saturating_mul(1000),
                source: HistorySource::Git,
                by: Some((*by).to_string()),
                label: Some(format!("{hash} {subject}")),
                size: 0,
            })
        })
        .collect()
}

/// Every version of a file, newest first: the saved ones, plus the last commits when `with_git` is set.
pub fn history_versions(
    store: &HistoryStore,
    folder: &str,
    rel: &str,
    with_git: bool,
) -> Vec<HistoryVersion> {
    let mut versions: Vec<HistoryVersion> = store
        .list(folder, rel)
        .into_iter()
        .map(|item| HistoryVersion {
            id: item.id,
            at: item.at,
            source: item.source,
            by: item.by,
            label: item.label,
            size: item.size,
        })
        .collect();
    if with_git {
        versions.extend(git_versions(folder, rel));
    }
    versions.sort_by_key(|version| std::cmp::Reverse(version.at));
    versions
}

fn git_text(folder: &str, hash: &str, rel: &str) -> Result<String, String> {
    if !is_commit_hash(hash) || repo_root(folder).is_none() {
        return Err("Unknown commit.".to_string());
    }
    let spec = format!("{hash}:./{rel}");
    let output = run_git(Path::new(folder), &["show", &spec], QUICK_TIMEOUT)
        .map_err(|_| "That commit has no copy of this file.".to_string())?;
    if !output.status.success() {
        return Err("That commit has no copy of this file.".to_string());
    }
    Ok(String::from_utf8_lossy(&output.stdout).into_owned())
}

/// The text of one version: a commit's copy of the file, or a saved one.
pub fn history_read(
    store: &HistoryStore,
    folder: &str,
    rel: &str,
    id: &str,
) -> Result<String, String> {
    if let Some(hash) = id.strip_prefix(GIT_PREFIX) {
        return git_text(folder, hash, rel);
    }
    store
        .read(folder, rel, id)
        .ok_or_else(|| "That version is no longer kept.".to_string())
}

/// Keeps a copy of the editor's text (unsaved buffer or the disk version) as a saved version.
pub fn history_snapshot(
    store: &HistoryStore,
    folder: &str,
    rel: &str,
    text: &str,
    source: HistorySource,
) -> Result<(), String> {
    let label = match source {
        HistorySource::Buffer => "Unsaved buffer kept",
        HistorySource::Disk => "Disk version kept",
        _ => return Err("Invalid snapshot.".to_string()),
    };
    store.record(
        folder,
        rel,
        text,
        RecordOptions {
            source,
            by: None,
            label: Some(label.to_string()),
            at: None,
        },
    );
    Ok(())
}
