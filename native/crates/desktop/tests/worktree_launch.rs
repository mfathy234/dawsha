use dawsha_desktop::worktree_launch::{create_worktree, short_id, started_text};
use std::time::{Duration, UNIX_EPOCH};

fn temp_folder(name: &str) -> std::path::PathBuf {
    std::env::temp_dir()
        .join(format!("dawsha-launch-{}", std::process::id()))
        .join(name)
}

#[test]
fn short_ids_are_eight_lowercase_hex_digits_and_follow_the_clock() {
    let early = short_id(UNIX_EPOCH + Duration::from_secs(1_800_000_000));
    let later = short_id(UNIX_EPOCH + Duration::from_secs(1_800_000_007));
    assert_eq!(early.len(), 8);
    assert!(early
        .bytes()
        .all(|b| b.is_ascii_hexdigit() && !b.is_ascii_uppercase()));
    assert_ne!(early, later);
}

#[test]
fn a_short_id_the_worktree_flow_rejects_is_reported_before_any_git_runs() {
    let folder = temp_folder("bad-id");
    let error =
        create_worktree(&folder.to_string_lossy(), "AB", None).expect_err("the id is too short");
    assert_eq!(error, "The worktree id is not valid.");
}

#[test]
fn a_folder_that_is_not_a_repository_says_so() {
    let folder = temp_folder("plain");
    std::fs::create_dir_all(&folder).expect("the temp folder is created");
    let error = create_worktree(&folder.to_string_lossy(), "abcd1234", None)
        .expect_err("a plain folder has no worktrees");
    assert!(error.contains("not a git repository"), "{error}");
    let _ = std::fs::remove_dir_all(&folder);
}

#[test]
fn the_started_line_names_the_branch() {
    assert_eq!(
        started_text("dawsha/abcd1234"),
        "Started in a new worktree on dawsha/abcd1234."
    );
}
