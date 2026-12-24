use crate::support::{git, make_repo};
use dawsha_git::{sanitize_baseline, session_baseline, session_status};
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
