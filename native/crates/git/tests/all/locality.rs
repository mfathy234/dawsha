//! A repository must not take git to another computer. No share is touched: every refusal comes from reading text.

use dawsha_git::check_local;
use std::fs;
use std::path::{Path, PathBuf};

fn repo(name: &str) -> PathBuf {
    let root = std::env::temp_dir().join(format!("dawsha-locality-{name}-{}", std::process::id()));
    let _ = fs::remove_dir_all(&root);
    fs::create_dir_all(root.join("src")).expect("a folder");
    root
}

fn put(path: &Path, text: &str) {
    fs::create_dir_all(path.parent().expect("a parent")).expect("a folder");
    fs::write(path, text).expect("a file");
}

#[test]
fn a_repository_that_names_a_share_is_refused_from_any_of_its_folders() {
    let cases = [
        ("gitdir", ".git", "gitdir: //host/share/x"),
        ("commondir", ".git/commondir", r"\\host\share"),
        (
            "worktree",
            ".git/config",
            "[core]\n\tworktree = //host/share",
        ),
        (
            "include",
            ".git/config",
            "[include]\n\tpath = \"\\\\\\\\host\\\\share\"",
        ),
        (
            "objects",
            ".git/objects/info/alternates",
            "//host/share/objects\n",
        ),
    ];
    for (name, file, text) in cases {
        let root = repo(name);
        put(&root.join(file), text);
        assert!(check_local(&root.join("src")).is_err(), "{name}");
    }
}

#[test]
fn ordinary_repositories_and_worktrees_pass() {
    let root = repo("plain");
    let config = "[core]\n\tbare = false\n[remote \"origin\"]\n\turl = //server/team/shop.git\n";
    put(&root.join(".git/config"), config);
    assert_eq!(check_local(&root.join("src")), Ok(()));

    let tree = repo("tree");
    let data = root.join(".git/worktrees/tree");
    put(&data.join("commondir"), "../..\n");
    put(&tree.join(".git"), &format!("gitdir: {}\n", data.display()));
    assert_eq!(check_local(&tree), Ok(()));
    assert_eq!(check_local(&repo("no git here")), Ok(()));
}
