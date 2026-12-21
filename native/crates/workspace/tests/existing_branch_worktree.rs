//! Existing branch worktree behavior using isolated local git repositories.

mod common;

use common::{add_worktree, commit_file, git, make_repo};
use dawsha_workspace::{
    create_existing_branch_worktree, list_existing_branches, PendingWorktrees, WorktreeStore,
};
use std::fs;
use std::time::Instant;

fn store() -> WorktreeStore {
    WorktreeStore::new(PendingWorktrees::new(Vec::new(), Box::new(|_| {})))
}

#[test]
fn lists_local_and_remote_branches_and_creates_an_existing_local_branch_worktree() {
    let repo = make_repo("existing-branch-local");
    git(&repo, &["switch", "-q", "-c", "feature/arabic"]);
    commit_file(&repo, "رسالة.txt", "مرحبا\n");
    let origin = repo.parent().expect("repo parent").join("remote.git");
    fs::create_dir_all(&origin).expect("remote folder");
    git(&origin, &["init", "-q", "--bare"]);
    let origin_text = origin.to_string_lossy().into_owned();
    git(&repo, &["remote", "add", "origin", &origin_text]);
    git(&repo, &["push", "-q", "-u", "origin", "feature/arabic"]);
    git(&repo, &["switch", "-q", "main"]);

    let branches = list_existing_branches(&repo.to_string_lossy()).expect("branches");
    assert!(branches
        .iter()
        .any(|branch| branch.name == "main" && branch.remote.is_none()));
    assert!(branches
        .iter()
        .any(|branch| branch.name == "feature/arabic" && branch.remote.is_none()));
    assert!(branches
        .iter()
        .any(|branch| branch.name == "origin/feature/arabic" && branch.remote.is_some()));

    let created = create_existing_branch_worktree(
        &mut store(),
        &repo.to_string_lossy(),
        "ab12cd34",
        "feature/arabic",
        Instant::now(),
    )
    .expect("existing branch worktree");
    assert_eq!(created.branch, "feature/arabic");
    assert_eq!(
        git(
            std::path::Path::new(&created.path),
            &["branch", "--show-current"]
        ),
        "feature/arabic"
    );
    assert!(std::path::Path::new(&created.path)
        .join("رسالة.txt")
        .exists());
}

#[test]
fn refuses_a_branch_checked_out_in_another_worktree_with_a_readable_message() {
    let repo = make_repo("existing-branch-checked-out");
    let other = add_worktree(&repo, "occupied");
    let result = create_existing_branch_worktree(
        &mut store(),
        &repo.to_string_lossy(),
        "ab12cd35",
        "feature/occupied",
        Instant::now(),
    );
    let expected_path = other.to_string_lossy().replace('\\', "/");
    assert_eq!(
        result.expect_err("checked out branch"),
        format!("Branch feature/occupied is already checked out in {expected_path}.")
    );
}

#[test]
fn creates_a_local_tracking_branch_for_a_remote_only_branch() {
    let repo = make_repo("existing-branch-remote");
    git(&repo, &["switch", "-q", "-c", "feature/remote-only"]);
    commit_file(&repo, "remote.txt", "remote\n");
    let origin = repo.parent().expect("repo parent").join("remote.git");
    fs::create_dir_all(&origin).expect("remote folder");
    git(&origin, &["init", "-q", "--bare"]);
    let origin_text = origin.to_string_lossy().into_owned();
    git(&repo, &["remote", "add", "origin", &origin_text]);
    git(&repo, &["push", "-q", "origin", "feature/remote-only"]);
    git(&repo, &["switch", "-q", "main"]);
    git(&repo, &["branch", "-D", "feature/remote-only"]);

    let created = create_existing_branch_worktree(
        &mut store(),
        &repo.to_string_lossy(),
        "ab12cd36",
        "origin/feature/remote-only",
        Instant::now(),
    )
    .expect("remote branch worktree");
    assert_eq!(created.branch, "feature/remote-only");
    assert_eq!(
        git(
            std::path::Path::new(&created.path),
            &["config", "--get", "branch.feature/remote-only.remote"]
        ),
        "origin"
    );
    assert!(std::path::Path::new(&created.path)
        .join("remote.txt")
        .exists());
}

#[test]
fn a_missing_or_empty_folder_has_no_existing_branches() {
    assert!(list_existing_branches("").is_err());
    assert!(list_existing_branches("C:\\missing\\dawsha-repository").is_err());
}
