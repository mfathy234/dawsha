mod common;

use common::{git, make_repo, temp_folder};
use dawsha_git::{repo_root, repo_status, sanitize_baseline, session_baseline, session_status};
use serde_json::{json, Value};
use std::fs::{self, File};
use std::path::Path;
use std::time::{Duration, SystemTime};

fn baseline_json(reference: Option<&str>, at: f64, untracked: &[&str]) -> Value {
    json!({ "ref": reference, "at": at, "untracked": untracked })
}

fn now_ms() -> f64 {
    SystemTime::now()
        .duration_since(SystemTime::UNIX_EPOCH)
        .map_or(0.0, |elapsed| elapsed.as_secs_f64() * 1000.0)
}

fn set_mtime_ms_ago(path: &Path, ms_ago: u64) {
    let when = SystemTime::now() - Duration::from_millis(ms_ago);
    File::options()
        .write(true)
        .open(path)
        .and_then(|file| file.set_modified(when))
        .expect("mtime should be set");
}

fn start_session(repo: &Path) -> Value {
    let started = session_baseline(&repo.to_string_lossy()).expect("baseline should be recorded");
    baseline_json(
        started.reference.as_deref(),
        started.at,
        &started
            .untracked
            .iter()
            .map(String::as_str)
            .collect::<Vec<_>>(),
    )
}

#[test]
fn baseline_is_a_commit_and_lists_the_untracked_files_that_existed() {
    let repo = make_repo("session-baseline");
    fs::write(repo.join("old-note.txt"), "already here\n").expect("old note");
    set_mtime_ms_ago(&repo.join("old-note.txt"), 60_000);
    let started = session_baseline(&repo.to_string_lossy()).expect("baseline");
    let reference = started.reference.clone().expect("a commit reference");
    assert_eq!(reference.len(), 40);
    assert_eq!(started.untracked, vec!["old-note.txt".to_string()]);
    assert_eq!(git(&repo, &["stash", "list"]), "");
}

#[test]
fn lists_only_what_changed_after_the_session_started_without_touching_the_stash() {
    let repo = make_repo("session-changes");
    fs::write(repo.join("src").join("a.ts"), "one\nbefore the session\n").expect("a");
    fs::write(repo.join("old-note.txt"), "already here\n").expect("old note");
    set_mtime_ms_ago(&repo.join("old-note.txt"), 60_000);
    let baseline = start_session(&repo);
    assert_eq!(git(&repo, &["stash", "list"]), "");

    fs::write(repo.join("src").join("b.ts"), "one\nsession edit\n").expect("b");
    fs::write(
        repo.join("src").join("a.ts"),
        "one\nbefore the session\nand during it\n",
    )
    .expect("a2");
    fs::write(repo.join("src").join("made.ts"), "by the agent\n").expect("made");
    let result = session_status(&repo.to_string_lossy(), &baseline).expect("status");
    assert!(!result.fell_back);
    let files: Vec<(String, Option<u64>, Option<u64>)> = result
        .status
        .info
        .files
        .iter()
        .map(|file| (file.path.clone(), file.added, file.removed))
        .collect();
    for expected in [
        ("src/a.ts", 1, 0),
        ("src/b.ts", 1, 0),
        ("src/made.ts", 1, 0),
    ] {
        assert!(
            files.contains(&(expected.0.to_string(), Some(expected.1), Some(expected.2))),
            "missing {expected:?} in {files:?}"
        );
    }
    assert!(files.iter().all(|file| file.0 != "old-note.txt"));
    assert_eq!(result.since, baseline["at"].as_f64().expect("at"));
}

#[test]
fn a_file_with_nothing_uncommitted_shows_no_session_change_once_it_is_back_as_it_was() {
    let repo = make_repo("session-committed");
    fs::write(repo.join("src").join("gone.ts"), "brief\n").expect("gone");
    let baseline = start_session(&repo);

    fs::write(
        repo.join("src").join("a.ts"),
        "one\ncommitted in the session\n",
    )
    .expect("a");
    fs::write(repo.join("src").join("made.ts"), "made and committed\n").expect("made");
    fs::remove_file(repo.join("src").join("b.ts")).expect("remove b");
    fs::write(repo.join("README.md"), "changed for a moment\n").expect("readme");
    git(&repo, &["add", "-A", "src/a.ts", "src/made.ts", "src/b.ts"]);
    git(&repo, &["commit", "-q", "-m", "session work"]);
    fs::write(repo.join("README.md"), "hello\n").expect("readme back");
    fs::remove_file(repo.join("src").join("gone.ts")).expect("remove gone");
    let listed = session_status(&repo.to_string_lossy(), &baseline).expect("status");
    assert!(listed.status.info.files.is_empty());
}

#[test]
fn falls_back_to_every_change_when_the_starting_commit_no_longer_exists() {
    let repo = make_repo("session-fallback");
    fs::write(repo.join("src").join("a.ts"), "changed\n").expect("a");
    let baseline = baseline_json(
        Some("deadbeefdeadbeefdeadbeefdeadbeefdeadbeef"),
        now_ms(),
        &[],
    );
    let result = session_status(&repo.to_string_lossy(), &baseline).expect("status");
    assert!(result.fell_back);
    let paths: Vec<&str> = result
        .status
        .info
        .files
        .iter()
        .map(|file| file.path.as_str())
        .collect();
    assert_eq!(paths, vec!["src/a.ts"]);
}

#[test]
fn an_untracked_file_is_listed_only_when_it_is_new_or_was_edited_since_the_start() {
    let repo = make_repo("session-untracked");
    fs::write(repo.join("kept.txt"), "before\n").expect("kept");
    fs::write(repo.join("edited.txt"), "before\n").expect("edited");
    set_mtime_ms_ago(&repo.join("kept.txt"), 60_000);
    set_mtime_ms_ago(&repo.join("edited.txt"), 60_000);
    let head = git(&repo, &["rev-parse", "HEAD"]);
    let baseline = baseline_json(
        Some(&head),
        now_ms() - 30_000.0,
        &["kept.txt", "edited.txt"],
    );
    fs::write(repo.join("edited.txt"), "after\n").expect("edit");
    let result = session_status(&repo.to_string_lossy(), &baseline).expect("status");
    let paths: Vec<&str> = result
        .status
        .info
        .files
        .iter()
        .map(|file| file.path.as_str())
        .collect();
    assert_eq!(paths, vec!["edited.txt"]);
    assert!(result.status.info.files[0].untracked);
    assert_eq!(result.status.info.files[0].added, Some(1));
}

#[test]
fn a_baseline_without_a_start_time_is_refused_after_the_folder_is_checked() {
    let repo = make_repo("session-refused");
    let error =
        session_status(&repo.to_string_lossy(), &json!({ "ref": null })).expect_err("refused");
    assert_eq!(error, "This session has no starting point recorded.");
}

#[test]
fn a_folder_outside_git_is_not_a_session() {
    let folder = temp_folder("session-outside");
    let error = session_status(&folder.to_string_lossy(), &baseline_json(None, 1.0, &[]))
        .expect_err("refused");
    assert_eq!(error, "This folder is not a git repository.");
    assert_eq!(repo_root(&folder.to_string_lossy()), None);
}

#[test]
fn repo_status_counts_an_untracked_text_file_and_skips_a_binary_one() {
    let repo = make_repo("status-untracked");
    fs::write(repo.join("notes.txt"), "one\ntwo").expect("notes");
    fs::write(repo.join("blob.bin"), [0u8, 1, 2]).expect("blob");
    let status = repo_status(&repo.to_string_lossy()).expect("status");
    let notes = status
        .info
        .files
        .iter()
        .find(|file| file.path == "notes.txt")
        .expect("notes entry");
    assert_eq!((notes.added, notes.removed), (Some(2), Some(0)));
    let blob = status
        .info
        .files
        .iter()
        .find(|file| file.path == "blob.bin")
        .expect("blob entry");
    assert_eq!(blob.added, None);
    assert_eq!(status.info.branch.as_deref(), Some("main"));
}

#[test]
fn sanitize_keeps_only_short_commit_ids_finite_times_and_text_paths() {
    let clean =
        sanitize_baseline(&json!({ "ref": "abcdef1", "at": 5.0, "untracked": ["a", 3, "b"] }))
            .expect("valid");
    assert_eq!(clean.reference.as_deref(), Some("abcdef1"));
    assert_eq!(clean.untracked, vec!["a".to_string(), "b".to_string()]);
    assert_eq!(
        sanitize_baseline(&json!({ "ref": "ABCDEF1", "at": 1 }))
            .expect("valid")
            .reference,
        None
    );
    assert_eq!(
        sanitize_baseline(&json!({ "ref": "abc", "at": 1 }))
            .expect("valid")
            .reference,
        None
    );
    assert_eq!(
        sanitize_baseline(&json!({ "ref": "a".repeat(65), "at": 1 }))
            .expect("valid")
            .reference,
        None
    );
    assert_eq!(
        sanitize_baseline(&json!({ "ref": "abcdef1", "at": "later" })),
        None
    );
    assert_eq!(sanitize_baseline(&json!({ "ref": "abcdef1" })), None);
    assert_eq!(sanitize_baseline(&json!("nope")), None);
    assert!(sanitize_baseline(&json!({ "at": 1 }))
        .expect("valid")
        .untracked
        .is_empty());
    let many: Vec<String> = (0..2_005).map(|index| format!("f{index}")).collect();
    assert_eq!(
        sanitize_baseline(&json!({ "at": 1, "untracked": many }))
            .expect("valid")
            .untracked
            .len(),
        2_000
    );
}
