use dawsha_turns::checkpoints::*;
use dawsha_turns::paths::normalize_restore_paths;
use std::path::PathBuf;

fn root() -> PathBuf {
    std::env::temp_dir()
        .join(format!("dawsha-turns-paths-{}", std::process::id()))
        .join("repo")
}

#[test]
fn accepts_clean_relative_and_inside_absolute_paths() {
    let root = root();
    let inside = root.join("b.ts");
    let out = normalize_restore_paths(
        &root,
        &[
            "src/a.ts".to_string(),
            inside.to_string_lossy().into_owned(),
        ],
    )
    .expect("clean paths");
    assert_eq!(out, vec!["src/a.ts".to_string(), "b.ts".to_string()]);
}

#[test]
fn rejects_every_path_outside_the_repository_or_under_git() {
    let root = root();
    let outside = root.join("..").join("x").to_string_lossy().into_owned();
    for bad in [
        "../x",
        "a/../../x",
        "/etc/passwd",
        "C:\\Windows\\x",
        ".git/config",
        ".GIT\\config",
        "",
        ".",
        outside.as_str(),
    ] {
        assert!(
            normalize_restore_paths(&root, &[bad.to_string()]).is_err(),
            "{bad} should be refused"
        );
    }
}

#[test]
fn rejects_an_empty_or_oversized_list_and_names_the_bad_path() {
    let root = root();
    assert_eq!(
        normalize_restore_paths(&root, &[]).unwrap_err(),
        "No files to restore."
    );
    let many: Vec<String> = (0..201).map(|i| format!("f{i}.txt")).collect();
    assert!(normalize_restore_paths(&root, &many).is_err());
    let err = normalize_restore_paths(&root, &["ok.txt".into(), "../nope".into()]).unwrap_err();
    assert!(err.contains("../nope"));
}

#[test]
fn drops_duplicates_and_keeps_arabic_names() {
    let root = root();
    let out = normalize_restore_paths(&root, &["مستند/ملف.txt".into(), "مستند/ملف.txt".into()])
        .expect("arabic path");
    assert_eq!(out, vec!["مستند/ملف.txt".to_string()]);
}

const SESSION: &str = "session-test";
const KEY: &str = "0123456789abcdef";

#[test]
fn builds_private_refs_and_keeps_undo_snapshots_apart() {
    assert_eq!(
        checkpoint_ref(SESSION, KEY).as_deref(),
        Some("refs/dawsha/checkpoints/session-test/0123456789abcdef")
    );
    assert_eq!(checkpoint_ref("../oops", KEY), None);
    assert_eq!(checkpoint_ref(SESSION, "../x"), None);
    assert_eq!(checkpoint_ref(SESSION, "0123456789ABCDEF"), None);
    assert!(valid_checkpoint_ref(
        SESSION,
        &format!("refs/dawsha/checkpoints/{SESSION}/{KEY}")
    ));
    assert!(!valid_checkpoint_ref(SESSION, "refs/heads/main"));
    assert!(!valid_checkpoint_ref(
        SESSION,
        &format!("refs/dawsha/undo/{SESSION}/1")
    ));
    assert_eq!(
        undo_ref(SESSION, 3).as_deref(),
        Some("refs/dawsha/undo/session-test/3")
    );
    assert_eq!(undo_ref(SESSION, 0), None);
    assert!(valid_undo_ref(SESSION, "refs/dawsha/undo/session-test/3"));
    assert!(!valid_undo_ref(SESSION, "refs/dawsha/undo/session-test/03"));
    assert!(!valid_undo_ref(SESSION, "refs/dawsha/undo/other/3"));
}

#[test]
fn next_undo_number_follows_the_highest_existing_snapshot() {
    let refs = vec![
        "refs/dawsha/undo/s/2".to_string(),
        "refs/dawsha/undo/s/9".to_string(),
        "refs/dawsha/undo/other/50".to_string(),
    ];
    assert_eq!(next_undo_number(&refs, "s"), 10);
    assert_eq!(next_undo_number(&[], "s"), 1);
}

#[test]
fn prunes_only_the_oldest_refs_beyond_the_limit() {
    let refs: Vec<String> = ["a", "b", "c", "d"].iter().map(|s| s.to_string()).collect();
    assert_eq!(refs_to_prune(&refs, 2), &refs[..2]);
    assert!(refs_to_prune(&refs[..1], 2).is_empty());
}
