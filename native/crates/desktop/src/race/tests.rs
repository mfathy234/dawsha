//! Races on made-up worktrees and a throwaway repository.

use super::*;

#[test]
fn task_words_make_a_valid_branch_prefix() {
    assert_eq!(branch_prefix("Add small side chat!"), "add-small-side-chat");
    assert!(
        branch_name_problem(&format!("item-1-{}", branch_prefix("Add small side chat!"))).is_none()
    );
}

#[test]
fn nul_diff_names_keep_non_latin_rename_paths() {
    let names = nul_paths("قديم.rs\0جديد.rs\0".as_bytes());
    let mut stats = b"1\t2\t\0".to_vec();
    stats.extend_from_slice("قديم.rs".as_bytes());
    stats.push(0);
    stats.extend_from_slice("جديد.rs".as_bytes());
    stats.push(0);
    let (added, removed) = parse_numstat(&stats).expect("valid rename stats");
    assert_eq!(names, ["قديم.rs", "جديد.rs"]);
    assert_eq!((added, removed), (1, 2));
}

#[test]
fn two_worktrees_start_and_a_failed_third_keeps_its_reason() {
    let first_slot = AgentSlot {
        name: "A".into(),
        kind: crate::pane::Kind::Claude,
        model: None,
    };
    let good_slot = AgentSlot {
        name: "B".into(),
        kind: crate::pane::Kind::Codex,
        model: None,
    };
    let third_slot = AgentSlot {
        name: "C".into(),
        kind: crate::pane::Kind::Antigravity,
        model: None,
    };
    let good = entry(
        &good_slot,
        SessionWorktree {
            path: "C:/safe/worktree".into(),
            branch: "preset/task-b".into(),
            warning: None,
        },
    );
    let also_good = entry(
        &first_slot,
        SessionWorktree {
            path: "C:/safe/worktree-2".into(),
            branch: "preset/task-c".into(),
            warning: None,
        },
    );
    let failed_third = failed(
        &third_slot,
        "preset/task-c".into(),
        "copy could not be made",
    );
    assert_eq!(good.state, RaceState::Starting);
    assert_eq!(also_good.state, RaceState::Starting);
    assert_eq!(
        failed_third.failure.as_deref(),
        Some("copy could not be made")
    );
    assert_eq!(good.kind, crate::pane::Kind::Codex);
    let mut record = RaceRecord {
        id: "race".into(),
        task: "task".into(),
        repo: String::new(),
        start_commit: String::new(),
        entries: vec![good, also_good, failed_third],
    };
    keep_one(&mut record, 0).expect("keep first result");
    keep_one(&mut record, 1).expect("keep second result");
    assert!(!record.entries[0].kept && record.entries[1].kept);
    assert_eq!(
        record.entries[2].failure.as_deref(),
        Some("copy could not be made")
    );
}

#[test]
fn cleanup_never_marks_an_open_session_folder_safe() {
    use std::fs;
    use std::time::{SystemTime, UNIX_EPOCH};
    let folder = std::env::temp_dir().join(format!(
        "dawsha-race-open-{}-{}",
        std::process::id(),
        SystemTime::now()
            .duration_since(UNIX_EPOCH)
            .expect("clock")
            .as_nanos()
    ));
    fs::create_dir_all(&folder).expect("temporary worktree folder");
    let slot = AgentSlot {
        name: "A".into(),
        kind: crate::pane::Kind::Claude,
        model: None,
    };
    let candidate = entry(
        &slot,
        SessionWorktree {
            path: folder.to_string_lossy().into_owned(),
            branch: "race/open".into(),
            warning: None,
        },
    );
    let kept = RaceEntry {
        kept: true,
        folder: String::new(),
        ..candidate.clone()
    };
    let record = RaceRecord {
        id: "race-open".into(),
        task: "test cleanup".into(),
        repo: folder.to_string_lossy().into_owned(),
        start_commit: String::new(),
        entries: vec![candidate, kept],
    };
    let opened = [folder.join("inside").to_string_lossy().into_owned()];
    let rows = cleanup_rows(
        folder.to_str().expect("temp path"),
        &record.entries,
        &opened,
    )
    .expect("kept race can check cleanup");
    assert_eq!(rows.len(), 1);
    assert!(!rows[0].safe);
    assert_eq!(
        rows[0].reason.as_deref(),
        Some("Its session is still open.")
    );
    let removed = remove_others(&record, &opened);
    assert_eq!(
        removed[0].reason.as_deref(),
        Some("Its session is still open.")
    );
    assert!(folder.is_dir());
    fs::remove_dir_all(folder).expect("remove temporary worktree folder");
}

#[test]
fn dirty_folder_is_refused_by_cleanup_check() {
    use std::fs;
    use std::time::{SystemTime, UNIX_EPOCH};
    let root = std::env::temp_dir().join(format!(
        "dawsha-race-{}-{}",
        std::process::id(),
        SystemTime::now()
            .duration_since(UNIX_EPOCH)
            .expect("clock")
            .as_nanos()
    ));
    let tree = root.join("tree");
    fs::create_dir_all(&root).expect("temporary repo folder");
    let git = |folder: &Path, args: &[&str]| {
        let result =
            dawsha_git::run_git(folder, args, Duration::from_secs(15)).expect("local git command");
        assert!(result.status.success(), "git command failed");
    };
    git(&root, &["init", "-b", "main"]);
    git(&root, &["config", "user.name", "Dawsha Test"]);
    git(&root, &["config", "user.email", "test@example.invalid"]);
    fs::write(root.join("base.txt"), "base").expect("base file");
    git(&root, &["add", "base.txt"]);
    git(&root, &["commit", "-m", "base"]);
    git(
        &root,
        &[
            "worktree",
            "add",
            "-b",
            "race/test",
            tree.to_str().expect("temp path"),
            "HEAD",
        ],
    );
    fs::write(tree.join("base.txt"), "changed").expect("dirty file");
    let entry = RaceEntry {
        agent: "A".into(),
        kind: crate::pane::Kind::Claude,
        model: None,
        branch: "race/test".into(),
        folder: tree.to_string_lossy().into_owned(),
        state: RaceState::Finished,
        worked: true,
        failure: None,
        kept: false,
        started_at: None,
        finished_at: None,
        cost: None,
    };
    let kept = RaceEntry {
        kept: true,
        folder: String::new(),
        ..entry.clone()
    };
    let rows = cleanup_rows(
        root.to_str().expect("temp path"),
        &[entry.clone(), kept.clone()],
        &[],
    )
    .expect("kept race can clean up");
    assert_eq!(rows.len(), 1);
    assert!(!rows[0].safe);
    assert!(rows[0]
        .reason
        .as_deref()
        .is_some_and(|reason| reason.contains("uncommitted")));
    let open = cleanup_rows(
        root.to_str().expect("temp path"),
        &[entry, kept],
        &[tree.to_string_lossy().into_owned()],
    )
    .expect("open worktree can be checked");
    assert_eq!(open.len(), 1);
    assert!(!open[0].safe);
    assert_eq!(
        open[0].reason.as_deref(),
        Some("Its session is still open.")
    );
    git(
        &root,
        &[
            "worktree",
            "remove",
            "--force",
            tree.to_str().expect("temp path"),
        ],
    );
    fs::remove_dir_all(root).expect("remove test folder");
}
