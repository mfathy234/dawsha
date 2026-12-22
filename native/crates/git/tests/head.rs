mod common;

use common::temp_folder;
use dawsha_git::{parse_gitdir_file, parse_head, read_head_branch};
use std::fs;
use std::path::Path;

const SHA: &str = "0123456789abcdef0123456789abcdef01234567";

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
fn parse_head_gives_a_short_id_when_detached() {
    assert_eq!(parse_head(&format!("{SHA}\n")), Some("0123456".into()));
    assert_eq!(
        parse_head(&format!("{}\n", "a".repeat(64))),
        Some("aaaaaaa".into())
    );
}

#[test]
fn parse_head_does_not_guess_at_anything_else() {
    assert_eq!(parse_head(""), None);
    assert_eq!(parse_head("ref: refs/heads/"), None);
    assert_eq!(parse_head("ref: refs/remotes/origin/main"), None);
    assert_eq!(parse_head("not a head"), None);
    assert_eq!(parse_head("0123456789"), None);
}

#[test]
fn parse_gitdir_file_resolves_relative_pointers_and_normalises_them() {
    assert_eq!(
        parse_gitdir_file(
            "gitdir: ../main/.git/worktrees/x\n",
            Path::new("C:\\work\\wt")
        ),
        Some(Path::new("C:\\work\\main\\.git\\worktrees\\x").to_path_buf())
    );
    assert_eq!(
        parse_gitdir_file(
            "gitdir: C:\\repo\\.git\\worktrees\\x\n",
            Path::new("elsewhere")
        ),
        Some(Path::new("C:\\repo\\.git\\worktrees\\x").to_path_buf())
    );
    assert_eq!(parse_gitdir_file("hello", Path::new("here")), None);
    assert_eq!(parse_gitdir_file("gitdir:   \n", Path::new("here")), None);
}

#[test]
fn read_head_branch_reads_a_checkout_and_a_folder_inside_it() {
    let root = temp_folder("head-checkout");
    fs::create_dir_all(root.join(".git")).expect("git folder");
    fs::create_dir_all(root.join("src").join("deep")).expect("nested folder");
    fs::write(
        root.join(".git").join("HEAD"),
        "ref: refs/heads/release/1.10.3\n",
    )
    .expect("HEAD");
    assert_eq!(read_head_branch(&root), Some("release/1.10.3".into()));
    assert_eq!(
        read_head_branch(&root.join("src").join("deep")),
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
fn read_head_branch_shows_the_short_id_for_a_detached_worktree() {
    let root = temp_folder("head-detached");
    let gitdir = root.join("gitdir");
    fs::create_dir_all(&gitdir).expect("gitdir");
    fs::write(gitdir.join("HEAD"), format!("{SHA}\n")).expect("HEAD");
    let worktree = root.join("wt");
    fs::create_dir_all(&worktree).expect("worktree folder");
    fs::write(worktree.join(".git"), "gitdir: ../gitdir\n").expect("pointer");
    assert_eq!(read_head_branch(&worktree), Some("0123456".into()));
}

#[test]
fn read_head_branch_returns_none_so_git_is_asked_instead() {
    let root = temp_folder("head-none");
    assert_eq!(read_head_branch(&root.join("nowhere")), None);
    fs::create_dir_all(root.join(".git")).expect("git folder");
    assert_eq!(read_head_branch(&root), None);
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
