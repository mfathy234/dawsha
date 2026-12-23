use dawsha_desktop::worktree_launch::create_worktree;

fn temp_folder(name: &str) -> std::path::PathBuf {
    std::env::temp_dir()
        .join(format!("dawsha-launch-{}", std::process::id()))
        .join(name)
}

#[test]
fn a_short_id_the_worktree_flow_rejects_is_reported_before_any_git_runs() {
    let folder = temp_folder("bad-id");
    let error =
        create_worktree(&folder.to_string_lossy(), "AB", None).expect_err("the id is too short");
    assert_eq!(error, "The worktree id is not valid.");
}
