use crate::support::temp_folder;
use dawsha_git::{parse_gitdir_file, parse_head, read_head_branch};
use std::fs;
use std::path::Path;

#[test]
fn parse_head_reads_branches_including_slashes() {
    assert_eq!(parse_head("ref: refs/heads/main\n"), Some("main".into()));
    assert_eq!(
        parse_head("ref: refs/heads/feature/rail-1103\r\n"),
        Some("feature/rail-1103".into())
    );
    assert_eq!(
        parse_head("ref: refs/heads/release/1.10.3\n"),
        Some("release/1.10.3".into())
    );
}

#[test]
fn read_head_branch_follows_a_worktree_file_to_its_own_head() {
    let root = temp_folder("head-worktree");
    let main = root.join("main");
    let gitdir = main.join(".git").join("worktrees").join("wt");
    fs::create_dir_all(&gitdir).expect("worktree gitdir");
    fs::write(main.join(".git").join("HEAD"), "ref: refs/heads/main\n").expect("main HEAD");
    fs::write(gitdir.join("HEAD"), "ref: refs/heads/side\n").expect("worktree HEAD");
    let worktree = root.join("wt");
    fs::create_dir_all(&worktree).expect("worktree folder");
    fs::write(
        worktree.join(".git"),
        format!("gitdir: {}\n", gitdir.display()),
    )
    .expect("pointer");
    assert_eq!(read_head_branch(&worktree), Some("side".into()));
}

#[test]
fn a_pointer_to_a_network_share_is_not_followed() {
    for target in [
        r"\\host\share\.git",
        "//host/share/.git",
        r"\/host/share/.git",
        r"\\?\UNC\host\share\.git",
        r"\??\UNC\host\share\.git",
    ] {
        assert_eq!(
            parse_gitdir_file(&format!("gitdir: {target}\n"), Path::new("C:\\work\\wt")),
            None,
            "{target}"
        );
    }
}
