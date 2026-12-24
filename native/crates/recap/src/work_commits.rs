//! Read-only git queries of the user's own commits in a session's window, so a teammate's commits never count as a session's work.

use crate::work_recap::{parse_commit_numstat, RecapChange};
use chrono::{DateTime, SecondsFormat, Utc};
use dawsha_git::run_git;
use std::path::Path;
use std::time::Duration;

const AUTHOR_TIMEOUT: Duration = Duration::from_secs(3);
const SUBJECTS_TIMEOUT: Duration = Duration::from_secs(3);
const CHANGES_TIMEOUT: Duration = Duration::from_secs(5);

/// The subjects of the commits on `branch` (HEAD when none) between `start` and `end` in milliseconds, by the user's email when one is set. Any failure gives none.
pub fn work_commits(folder: &Path, branch: Option<&str>, start: i64, end: i64) -> Vec<String> {
    run_log(
        folder,
        branch,
        start,
        end,
        &["--format=%s"],
        SUBJECTS_TIMEOUT,
    )
    .map(|text| {
        text.trim()
            .lines()
            .filter(|line| !line.is_empty())
            .map(str::to_string)
            .collect()
    })
    .unwrap_or_default()
}

/// The files and lines the same commits changed; a failure or an invalid window or branch counts as nothing changed.
pub fn work_commit_changes(
    folder: &Path,
    branch: Option<&str>,
    start: i64,
    end: i64,
) -> RecapChange {
    run_log(
        folder,
        branch,
        start,
        end,
        &["--numstat", "--format=%H"],
        CHANGES_TIMEOUT,
    )
    .map(|text| parse_commit_numstat(&text))
    .unwrap_or_default()
}

fn run_log(
    folder: &Path,
    branch: Option<&str>,
    start: i64,
    end: i64,
    shape: &[&str],
    timeout: Duration,
) -> Option<String> {
    let branch = branch.filter(|name| !name.is_empty());
    if branch.is_some_and(|name| !is_valid_branch(name)) || end < start {
        return None;
    }
    let since = iso_time(start)?;
    let until = iso_time(end)?;
    let target = branch.map_or_else(|| "HEAD".to_string(), |name| format!("refs/heads/{name}"));
    let mut args: Vec<String> = vec!["log".to_string()];
    args.extend(shape.iter().map(|part| part.to_string()));
    args.push(format!("--since={since}"));
    args.push(format!("--until={until}"));
    if let Some(author) = repo_author(folder) {
        args.push("--fixed-strings".to_string());
        args.push(format!("--author={author}"));
    }
    args.push(target);
    args.push("--".to_string());
    let refs: Vec<&str> = args.iter().map(String::as_str).collect();
    run_git(folder, &refs, timeout)
        .ok()
        .map(|out| String::from_utf8_lossy(&out.stdout).into_owned())
}

/// The repository's configured author email; none when it is unset or empty, so every author counts.
fn repo_author(folder: &Path) -> Option<String> {
    let out = run_git(folder, &["config", "user.email"], AUTHOR_TIMEOUT).ok()?;
    let email = String::from_utf8_lossy(&out.stdout).trim().to_string();
    (!email.is_empty()).then_some(email)
}

fn iso_time(ms: i64) -> Option<String> {
    DateTime::<Utc>::from_timestamp_millis(ms)
        .map(|at| at.to_rfc3339_opts(SecondsFormat::Millis, true))
}

/// The branch-name rules git enforces, so a name taken from a transcript can never become a git option.
fn is_valid_branch(name: &str) -> bool {
    let bad_char = |c: char| c.is_whitespace() || c < ' ' || c == '\x7f' || "~^:?*[\\".contains(c);
    !(name.trim().is_empty()
        || name.starts_with('-')
        || name.chars().any(bad_char)
        || name.contains("..")
        || name.contains("@{")
        || name.contains("//")
        || name == "@"
        || name.starts_with('/')
        || name.ends_with('/')
        || name.ends_with('.')
        || name.ends_with(".lock")
        || name
            .split('/')
            .any(|part| part.starts_with('.') || part.ends_with(".lock")))
}
