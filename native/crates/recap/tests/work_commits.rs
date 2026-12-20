//! Ported from tests/unit/workCollector.test.ts (the commit reads): the user's own commits on the recorded branch in the window, read safely.

use chrono::DateTime;
use dawsha_recap::work_commits::{work_commit_changes, work_commits};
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

#[test]
fn reads_head_when_no_branch_is_recorded_and_nothing_for_a_bad_window_or_folder() {
    let dir = repo("head");
    git(&dir, &["config", "user.email", ""]);
    git(&dir, &["commit", "--allow-empty", "-m", "feat: head"]);
    let start = ms("2026-10-16T10:00:00Z");
    let end = ms("2026-10-16T11:00:00Z");
    assert_eq!(work_commits(&dir, None, start, end), vec!["feat: head"]);
    assert!(work_commits(&dir, None, end, start).is_empty());
    let not_a_repo = scratch("not-a-repo");
    assert!(work_commits(&not_a_repo, None, start, end).is_empty());
    assert!(work_commits(Path::new("Z:/dawsha-missing-folder"), None, start, end).is_empty());
}

#[test]
fn limits_commits_to_the_user_email_when_one_is_set() {
    let dir = repo("author");
    git(&dir, &["config", "user.email", "work@example.invalid"]);
    git(&dir, &["commit", "--allow-empty", "-m", "feat: mine"]);
    let status = Command::new("git")
        .args(["commit", "--allow-empty", "-m", "fix: theirs"])
        .current_dir(&dir)
        .env("GIT_AUTHOR_NAME", "Other Person")
        .env("GIT_AUTHOR_EMAIL", "other@example.invalid")
        .env("GIT_COMMITTER_NAME", "Work Test")
        .env("GIT_COMMITTER_EMAIL", "work@example.invalid")
        .env("GIT_AUTHOR_DATE", "2026-10-16T10:45:00Z")
        .env("GIT_COMMITTER_DATE", "2026-10-16T10:45:00Z")
        .status()
        .expect("git runs");
    assert!(status.success());
    let start = ms("2026-10-16T10:00:00Z");
    let end = ms("2026-10-16T11:00:00Z");
    assert_eq!(
        work_commits(&dir, Some("feature/123"), start, end),
        vec!["feat: mine"]
    );
}

#[test]
fn sums_the_files_and_lines_of_the_window_commits() {
    let dir = repo("changes");
    git(&dir, &["config", "user.email", ""]);
    fs::write(dir.join("ملف.txt"), "one\ntwo\nthree\n").expect("a file");
    git(&dir, &["add", "-A"]);
    git(&dir, &["commit", "-m", "feat: add"]);
    let start = ms("2026-10-16T10:00:00Z");
    let end = ms("2026-10-16T11:00:00Z");
    let change = work_commit_changes(&dir, Some("feature/123"), start, end);
    assert_eq!((change.files, change.added, change.removed), (1, 3, 0));
    assert_eq!(change.commits.as_ref().map(Vec::len), Some(1));
    assert_eq!(
        work_commit_changes(&dir, Some("feature/123"), end, start).files,
        0
    );
    assert_eq!(
        work_commit_changes(&dir, Some("--all"), start, end).files,
        0
    );
}
