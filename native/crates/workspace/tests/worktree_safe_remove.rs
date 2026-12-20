//! Removing a session worktree after its work is merged: refusals, junction safety and the ignored-file rule.

mod common;

use common::{commit_file, git, link_dir, temp_folder};
use dawsha_workspace::{
    detach_links, ignored_blockers, remove_worktree_safely, scan_links, SafeRemoveRequest,
};
use std::fs;
use std::path::{Path, PathBuf};

struct Fixture {
    repo: PathBuf,
    tree: PathBuf,
    target: PathBuf,
    head: String,
}

fn fixture(name: &str) -> Fixture {
    let root = temp_folder(name);
    let repo = root.join("acme");
    fs::create_dir_all(&repo).expect("repo folder");
    git(&repo, &["init", "-q", "-b", "main"]);
    fs::write(repo.join(".gitignore"), "node_modules\nbuild\ndata\n").expect("gitignore");
    commit_file(&repo, "a.txt", "one\n");
    let tree = root.join("acme-wt");
    git(
        &repo,
        &[
            "worktree",
            "add",
            "-q",
            "-b",
            "feature/x",
            &tree.to_string_lossy(),
            "HEAD",
        ],
    );
    let target = root.join("shared-modules");
    fs::create_dir_all(target.join("pkg")).expect("shared");
    fs::write(target.join("pkg").join("index.js"), "keep me\n").expect("shared file");
    link_dir(&target, &tree.join("node_modules"));
    let head = git(&tree, &["rev-parse", "HEAD"]);
    Fixture {
        repo,
        tree,
        target,
        head,
    }
}

fn request(f: &Fixture) -> SafeRemoveRequest {
    SafeRemoveRequest {
        repo: f.repo.to_string_lossy().into_owned(),
        path: f.tree.to_string_lossy().into_owned(),
        branch: "feature/x".to_string(),
        head_sha: Some(f.head.clone()),
        strict: true,
        dry_run: false,
    }
}

#[test]
fn removes_the_worktree_without_touching_what_a_junction_points_at() {
    let f = fixture("sr-junction");
    assert_eq!(scan_links(&f.tree).links, vec![f.tree.join("node_modules")]);
    assert_eq!(remove_worktree_safely(&request(&f)), Ok(()));
    assert!(!f.tree.exists());
    assert_eq!(
        fs::read_to_string(f.target.join("pkg").join("index.js")).expect("read"),
        "keep me\n"
    );
    assert!(!git(&f.repo, &["worktree", "list", "--porcelain"]).contains("acme-wt"));
}

#[test]
fn unlinks_a_link_nested_deeper_in_the_tree_too() {
    let f = fixture("sr-nested");
    fs::create_dir_all(f.tree.join("build").join("er")).expect("nested");
    link_dir(&f.target, &f.tree.join("build").join("er").join("linked"));
    assert_eq!(scan_links(&f.tree).links.len(), 2);
    assert_eq!(remove_worktree_safely(&request(&f)), Ok(()));
    assert!(f.target.join("pkg").join("index.js").exists());
}

#[test]
fn refuses_a_worktree_with_uncommitted_changes_and_leaves_its_link_alone() {
    let f = fixture("sr-dirty");
    fs::write(f.tree.join("a.txt"), "changed\n").expect("write");
    let result = remove_worktree_safely(&request(&f));
    let message = result.expect_err("dirty worktree must be refused");
    assert!(message.contains("uncommitted"));
    assert!(f
        .tree
        .join("node_modules")
        .join("pkg")
        .join("index.js")
        .exists());
}

#[test]
fn refuses_commits_on_no_remote_but_accepts_ones_the_pull_request_already_has() {
    let f = fixture("sr-unpushed");
    fs::write(f.tree.join("b.txt"), "two\n").expect("write");
    git(&f.tree, &["add", "."]);
    git(&f.tree, &["commit", "-q", "-m", "second"]);
    let mut refused = request(&f);
    refused.head_sha = Some(f.head.clone());
    let message = remove_worktree_safely(&refused).expect_err("unpushed commit must be refused");
    assert!(message.contains("not on any remote"));
    assert!(f.tree.exists());
    let mut on_pr = request(&f);
    on_pr.head_sha = Some(git(&f.tree, &["rev-parse", "HEAD"]));
    assert_eq!(remove_worktree_safely(&on_pr), Ok(()));
}

#[test]
fn checks_without_removing_on_a_dry_run_and_never_touches_the_main_checkout() {
    let f = fixture("sr-dry");
    let mut dry = request(&f);
    dry.dry_run = true;
    assert_eq!(remove_worktree_safely(&dry), Ok(()));
    assert!(f.tree.join("node_modules").exists());
    let mut main = request(&f);
    main.path = f.repo.to_string_lossy().into_owned();
    assert!(remove_worktree_safely(&main).is_err());
    assert!(f.repo.join("a.txt").exists());
}

#[test]
fn keeps_a_worktree_with_ignored_data_but_not_one_with_only_build_folders_or_included_copies() {
    let f = fixture("sr-ignored");
    fs::create_dir_all(f.tree.join("data")).expect("data");
    fs::write(f.tree.join("data").join("local.db"), "precious").expect("db");
    let mut dry = request(&f);
    dry.dry_run = true;
    let message = remove_worktree_safely(&dry).expect_err("ignored data must be kept");
    assert!(message.contains("data/local.db"));
    fs::write(f.repo.join(".worktreeinclude"), "data/*.db").expect("include");
    assert_eq!(remove_worktree_safely(&dry), Ok(()));
    fs::create_dir_all(f.tree.join("build")).expect("build");
    fs::write(f.tree.join("build").join("out.js"), "x").expect("out");
    assert_eq!(remove_worktree_safely(&dry), Ok(()));
}

#[test]
fn filters_ignored_paths() {
    let paths: Vec<String> = [
        "node_modules/",
        "a/dist/x.js",
        ".env",
        "data/local.db",
        "src/.venv/lib/y.py",
        "notes/todo.txt",
    ]
    .iter()
    .map(|path| path.to_string())
    .collect();
    assert_eq!(
        ignored_blockers(&paths, &[]),
        vec![".env", "data/local.db", "notes/todo.txt"]
    );
    assert_eq!(
        ignored_blockers(&paths, &[".env".to_string(), "data/*.db".to_string()]),
        vec!["notes/todo.txt"]
    );
}

#[test]
fn detaches_every_link_and_proves_none_is_left() {
    let f = fixture("sr-detach");
    assert_eq!(detach_links(&f.tree), None);
    assert!(!Path::new(&f.tree.join("node_modules")).exists());
    assert!(f.target.join("pkg").join("index.js").exists());
}
