use dawsha_turns::checkpoints::*;
use dawsha_turns::paths::normalize_restore_paths;
use std::path::PathBuf;

fn root() -> PathBuf {
    std::env::temp_dir()
        .join(format!("dawsha-turns-paths-{}", std::process::id()))
        .join("repo")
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
        if cfg!(windows) {
            ".GIT\\config"
        } else {
            ".GIT/config"
        },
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
