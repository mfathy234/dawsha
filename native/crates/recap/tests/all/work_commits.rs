//! Ported from tests/unit/workCollector.test.ts (the commit reads): the user's own commits on the recorded branch in the window, read safely.

use chrono::DateTime;
use dawsha_recap::work_commits::work_commits;
use std::fs;
use std::path::{Path, PathBuf};
use std::process::Command;

fn ms(text: &str) -> i64 {
    DateTime::parse_from_rfc3339(text)
        .expect("a valid time")
        .timestamp_millis()
}

fn scratch(name: &str) -> PathBuf {
    let dir = std::env::temp_dir().join(format!("dawsha-work-git-{name}-{}", std::process::id()));
    let _ = fs::remove_dir_all(&dir);
    fs::create_dir_all(&dir).expect("a scratch folder");
    dir
}

fn git(repo: &Path, args: &[&str]) {
    let status = Command::new("git")
        .args(args)
        .current_dir(repo)
        .env("GIT_AUTHOR_NAME", "Work Test")
        .env("GIT_AUTHOR_EMAIL", "work@example.invalid")
        .env("GIT_COMMITTER_NAME", "Work Test")
        .env("GIT_COMMITTER_EMAIL", "work@example.invalid")
        .env("GIT_AUTHOR_DATE", "2026-10-16T10:30:00Z")
        .env("GIT_COMMITTER_DATE", "2026-10-16T10:30:00Z")
        .status()
        .expect("git runs");
    assert!(status.success(), "git {args:?} failed");
}

fn repo(name: &str) -> PathBuf {
    let dir = scratch(name);
    git(&dir, &["init", "-b", "feature/123"]);
    git(&dir, &["config", "core.autocrlf", "false"]);
    dir
}

#[test]
fn reads_commits_from_the_recorded_branch_and_time_window_for_all_authors() {
    let dir = repo("commits");
    // This case exercises all authors; an empty email means no author filter.
    git(&dir, &["config", "user.email", ""]);
    git(&dir, &["commit", "--allow-empty", "-m", "feat: stock"]);
    git(&dir, &["checkout", "-b", "fix/456"]);
    git(&dir, &["commit", "--allow-empty", "-m", "fix: unrelated"]);
    let start = ms("2026-10-16T10:00:00Z");
    let end = ms("2026-10-16T11:00:00Z");
    assert_eq!(
        work_commits(&dir, Some("feature/123"), start, end),
        vec!["feat: stock"]
    );
    assert!(work_commits(&dir, Some("feature/123"), end, end + 1000).is_empty());
    assert!(work_commits(&dir, Some("--all"), start, end).is_empty());
    assert!(work_commits(&dir, Some("missing"), start, end).is_empty());
}
