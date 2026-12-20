//! Worktree cleanup against real temporary repositories: what each linked worktree is, and what a removal may touch.

mod common;

use common::{
    add_worktree, branch_names, commit_file, git, link_dir, repo_with_origin, temp_folder,
};
use dawsha_workspace::{
    is_risky, is_safe, list_cleanup, run_cleanup, CleanupCandidate, CleanupItem, CleanupRequest,
    ListOptions,
};
use std::collections::HashMap;
use std::fs;
use std::path::{Path, PathBuf};

fn list_map(
    repo: &Path,
    open: &[String],
    options: &ListOptions,
) -> HashMap<String, CleanupCandidate> {
    let result = list_cleanup(&repo.to_string_lossy(), open, options).expect("listing should work");
    result
        .candidates
        .into_iter()
        .map(|candidate| (candidate.branch.clone(), candidate))
        .collect()
}

fn item(path: &Path, branch: &str, force: bool, delete_branch: bool) -> CleanupItem {
    CleanupItem {
        path: path.to_string_lossy().into_owned(),
        branch: branch.to_string(),
        force,
        delete_branch,
    }
}

fn request(repo: &Path, items: Vec<CleanupItem>) -> CleanupRequest {
    CleanupRequest {
        repo: repo.to_string_lossy().into_owned(),
        open_paths: Vec::new(),
        items,
        merged_heads: HashMap::new(),
    }
}

#[test]
fn classifies_merged_dirty_never_pushed_pushed_and_rebase_merged_worktrees() {
    let (repo, _origin) = repo_with_origin("cl-classify");
    add_worktree(&repo, "merged");
    let dirty = add_worktree(&repo, "dirty");
    fs::write(dirty.join("draft.txt"), "x\n").expect("write draft");
    let unpushed = add_worktree(&repo, "unpushed");
    commit_file(&unpushed, "work.txt", "work\n");
    let pushed = add_worktree(&repo, "pushed");
    commit_file(&pushed, "pushed.txt", "pushed\n");
    git(&pushed, &["push", "-q", "-u", "origin", "feature/pushed"]);
    let rebased = add_worktree(&repo, "rebased");
    commit_file(&rebased, "same.txt", "same\n");
    commit_file(&repo, "other.txt", "other\n");
    git(&repo, &["cherry-pick", "feature/rebased"]);
    git(&repo, &["push", "-q", "origin", "main"]);

    let found = list_map(&repo, &[], &ListOptions::default());
    let mut keys: Vec<&String> = found.keys().collect();
    keys.sort();
    assert_eq!(
        keys,
        [
            "feature/dirty",
            "feature/merged",
            "feature/pushed",
            "feature/rebased",
            "feature/unpushed"
        ]
    );
    assert!(is_safe(&found["feature/merged"]));
    assert!(found["feature/merged"].merged);
    assert!(found["feature/dirty"].merged);
    assert_eq!(found["feature/dirty"].dirty_files, 1);
    assert!(is_risky(&found["feature/dirty"]));
    assert!(!found["feature/unpushed"].merged);
    assert_eq!(found["feature/unpushed"].ahead, 1);
    assert!(!found["feature/unpushed"].has_upstream);
    assert!(is_risky(&found["feature/unpushed"]));
    assert!(!found["feature/pushed"].merged);
    assert_eq!(found["feature/pushed"].ahead, 0);
    assert!(found["feature/pushed"].has_upstream);
    assert!(!is_safe(&found["feature/pushed"]) && !is_risky(&found["feature/pushed"]));
    assert!(found["feature/rebased"].merged);
    assert_eq!(found["feature/rebased"].ahead, 0);
    assert!(is_safe(&found["feature/rebased"]));
}

#[test]
fn marks_a_session_folder_a_missing_folder_and_a_lock() {
    let (repo, _origin) = repo_with_origin("cl-flags");
    let busy = add_worktree(&repo, "busy");
    let gone = add_worktree(&repo, "gone");
    let locked = add_worktree(&repo, "locked");
    git(&repo, &["worktree", "lock", &locked.to_string_lossy()]);
    fs::remove_dir_all(&gone).expect("remove gone folder");
    let open = vec![format!("{}/", busy.to_string_lossy())];
    let found = list_map(&repo, &open, &ListOptions::default());
    assert!(found["feature/busy"].in_use);
    assert!(found["feature/gone"].missing);
    assert!(!found["feature/gone"].in_use);
    assert!(is_safe(&found["feature/gone"]));
    assert!(found["feature/locked"].locked);
    assert!(!is_safe(&found["feature/locked"]));
}

#[test]
fn counts_a_branch_as_merged_when_a_merged_pull_request_ends_on_its_head() {
    let (repo, _origin) = repo_with_origin("cl-squash");
    let squashed = add_worktree(&repo, "squashed");
    commit_file(&squashed, "big.txt", "big\n");
    let sha = git(&squashed, &["rev-parse", "HEAD"]);
    let without = list_map(&repo, &[], &ListOptions::default());
    assert!(!without["feature/squashed"].merged);
    assert_eq!(without["feature/squashed"].ahead, 1);
    let mut heads = HashMap::new();
    heads.insert("feature/squashed".to_string(), sha);
    let with_hint = list_map(
        &repo,
        &[],
        &ListOptions {
            refresh: false,
            merged_heads: heads,
        },
    );
    assert!(with_hint["feature/squashed"].merged);
    assert_eq!(with_hint["feature/squashed"].ahead, 0);
    assert!(is_safe(&with_hint["feature/squashed"]));
}

#[test]
fn measures_against_the_local_main_when_there_is_no_remote() {
    let root = temp_folder("cl-noremote");
    let repo = root.join("repo");
    fs::create_dir_all(&repo).expect("repo folder");
    git(&repo, &["init", "-q", "-b", "main"]);
    commit_file(&repo, "a.txt", "one\n");
    add_worktree(&repo, "x");
    let result = list_cleanup(&repo.to_string_lossy(), &[], &ListOptions::default()).expect("list");
    let row = &result.candidates[0];
    assert_eq!(row.branch, "feature/x");
    assert!(row.merged);
    assert_eq!(row.ahead, 0);
    assert!(!row.has_upstream);
}

#[test]
fn fetches_only_when_asked_to_refresh() {
    let (repo, _origin) = repo_with_origin("cl-refresh");
    let quiet = list_cleanup(&repo.to_string_lossy(), &[], &ListOptions::default()).expect("list");
    assert_eq!(quiet.fetch_error, None);
    let refreshed = list_cleanup(
        &repo.to_string_lossy(),
        &[],
        &ListOptions {
            refresh: true,
            merged_heads: HashMap::new(),
        },
    )
    .expect("list");
    assert_eq!(refreshed.fetch_error, None);
}

#[test]
fn matches_a_missing_worktree_and_a_session_folder_through_a_symlinked_project_folder() {
    let (repo, _origin) = repo_with_origin("cl-alias");
    let gone = add_worktree(&repo, "gone");
    let busy = add_worktree(&repo, "busy");
    let root = repo.parent().expect("root").to_path_buf();
    let alias = root.join("alias");
    link_dir(&root, &alias);
    let via_alias = |path: &Path| alias.join(path.strip_prefix(&root).expect("inside root"));
    fs::remove_dir_all(&gone).expect("remove gone");
    let open = vec![via_alias(&busy).to_string_lossy().into_owned()];
    let found = list_map(&repo, &open, &ListOptions::default());
    assert!(found["feature/busy"].in_use);
    let outcome = run_cleanup(&request(
        &repo,
        vec![item(&via_alias(&gone), "feature/gone", false, false)],
    ))
    .expect("cleanup");
    assert_eq!(
        outcome.removed,
        vec![via_alias(&gone).to_string_lossy().into_owned()]
    );
    assert!(outcome.failed.is_empty());
    assert!(!git(&repo, &["worktree", "list", "--porcelain"]).contains("repo-gone"));
}

#[test]
fn removes_a_merged_worktree_with_a_junction_and_leaves_the_target_alone() {
    let (repo, _origin) = repo_with_origin("cl-junction");
    let tree = add_worktree(&repo, "linked");
    let shared = repo.parent().expect("root").join("shared");
    fs::create_dir_all(shared.join("pkg")).expect("shared folder");
    fs::write(shared.join("pkg").join("index.js"), "keep me\n").expect("write shared file");
    link_dir(&shared, &tree.join("node_modules"));
    fs::create_dir_all(tree.join("packages").join("web")).expect("nested folder");
    link_dir(
        &shared,
        &tree.join("packages").join("web").join("node_modules"),
    );
    let outcome = run_cleanup(&request(
        &repo,
        vec![item(&tree, "feature/linked", false, true)],
    ))
    .expect("cleanup");
    assert_eq!(outcome.removed, vec![tree.to_string_lossy().into_owned()]);
    assert_eq!(outcome.branches_deleted, vec!["feature/linked".to_string()]);
    assert!(outcome.failed.is_empty());
    assert!(!tree.exists());
    assert_eq!(
        fs::read_to_string(shared.join("pkg").join("index.js")).expect("read shared"),
        "keep me\n"
    );
    assert!(!branch_names(&repo).contains("feature/linked"));
}

#[test]
fn keeps_a_worktree_a_session_uses_even_when_asked() {
    let (repo, _origin) = repo_with_origin("cl-busy");
    let tree = add_worktree(&repo, "busy");
    let mut asked = request(&repo, vec![item(&tree, "feature/busy", false, false)]);
    asked.open_paths = vec![tree.to_string_lossy().into_owned()];
    let outcome = run_cleanup(&asked).expect("cleanup");
    assert!(outcome.removed.is_empty());
    assert_eq!(outcome.failed.len(), 1);
    assert!(tree.exists());
}

#[test]
fn lists_ignored_env_data_as_risky_and_keeps_it_unless_forced() {
    let (repo, _origin) = repo_with_origin("cl-env");
    let root = repo.parent().expect("root").to_path_buf();
    let tree = add_worktree(&repo, "envful");
    let plain = add_worktree(&repo, "plain");
    for folder in [&tree, &plain] {
        fs::create_dir_all(folder.join("node_modules")).expect("node_modules");
        fs::write(folder.join("node_modules").join("a.js"), "x\n").expect("write");
    }
    let exclude = root.join("exclude");
    fs::write(&exclude, ".env\n").expect("write exclude");
    git(
        &tree,
        &["config", "core.excludesFile", &exclude.to_string_lossy()],
    );
    fs::write(tree.join(".env"), "SECRET=1\n").expect("write env");
    let found = list_map(&repo, &[], &ListOptions::default());
    assert_eq!(found["feature/plain"].ignored_files, 0);
    let envful = &found["feature/envful"];
    assert_eq!(envful.ignored_files, 1);
    assert_eq!(envful.ignored_names, vec![".env".to_string()]);
    assert!(is_risky(envful));
    assert!(!is_safe(envful));
    let refused = run_cleanup(&request(
        &repo,
        vec![item(&tree, "feature/envful", false, false)],
    ))
    .expect("cleanup");
    assert!(refused.removed.is_empty());
    assert_eq!(refused.failed.len(), 1);
    assert!(tree.join(".env").exists());
}

#[test]
fn keeps_a_risky_worktree_unless_the_item_forces_it_and_keeps_its_branch() {
    let (repo, _origin) = repo_with_origin("cl-risky");
    let tree = add_worktree(&repo, "dirty");
    fs::write(tree.join("draft.txt"), "x\n").expect("write");
    let refused = run_cleanup(&request(
        &repo,
        vec![item(&tree, "feature/dirty", false, false)],
    ))
    .expect("cleanup");
    assert!(refused.removed.is_empty());
    assert!(tree.join("draft.txt").exists());
    let forced = run_cleanup(&request(
        &repo,
        vec![item(&tree, "feature/dirty", true, false)],
    ))
    .expect("cleanup");
    assert_eq!(forced.removed, vec![tree.to_string_lossy().into_owned()]);
    assert!(branch_names(&repo).contains("feature/dirty"));
}

#[test]
fn never_deletes_the_branch_of_an_unmerged_worktree() {
    let (repo, _origin) = repo_with_origin("cl-unmerged");
    let tree = add_worktree(&repo, "work");
    commit_file(&tree, "w.txt", "w\n");
    let outcome = run_cleanup(&request(
        &repo,
        vec![item(&tree, "feature/work", true, true)],
    ))
    .expect("cleanup");
    assert_eq!(outcome.removed, vec![tree.to_string_lossy().into_owned()]);
    assert!(outcome.branches_deleted.is_empty());
    assert!(branch_names(&repo).contains("feature/work"));
}

#[test]
fn forgets_a_worktree_whose_folder_is_gone_and_removes_a_locked_one() {
    let (repo, _origin) = repo_with_origin("cl-gone-locked");
    let gone = add_worktree(&repo, "gone");
    let locked = add_worktree(&repo, "locked");
    git(&repo, &["worktree", "lock", &locked.to_string_lossy()]);
    fs::remove_dir_all(&gone).expect("remove gone");
    let outcome = run_cleanup(&request(
        &repo,
        vec![
            item(&gone, "feature/gone", false, false),
            item(&locked, "feature/locked", true, false),
        ],
    ))
    .expect("cleanup");
    assert_eq!(
        outcome.removed,
        vec![
            gone.to_string_lossy().into_owned(),
            locked.to_string_lossy().into_owned()
        ]
    );
    assert!(outcome.failed.is_empty());
    assert!(!git(&repo, &["worktree", "list", "--porcelain"]).contains("repo-gone"));
    assert!(!locked.exists());
}

#[test]
fn refuses_the_main_checkout_and_anything_git_does_not_list() {
    let (repo, _origin) = repo_with_origin("cl-main");
    let elsewhere: PathBuf = repo.parent().expect("root").join("elsewhere");
    let outcome = run_cleanup(&request(
        &repo,
        vec![
            item(&repo, "main", true, false),
            item(&elsewhere, "", false, false),
        ],
    ))
    .expect("cleanup");
    assert!(outcome.removed.is_empty());
    assert_eq!(outcome.failed.len(), 2);
    assert_eq!(outcome.failed[0].path, repo.to_string_lossy());
    assert!(repo.join("a.txt").exists());
}

#[test]
fn needs_at_least_one_valid_item() {
    let (repo, _origin) = repo_with_origin("cl-items");
    let empty = run_cleanup(&request(&repo, Vec::new()));
    assert_eq!(
        empty,
        Err("Choose at least one worktree to remove.".to_string())
    );
    let blank = run_cleanup(&request(
        &repo,
        vec![item(Path::new(""), "x", false, false)],
    ));
    assert_eq!(
        blank,
        Err("Choose at least one worktree to remove.".to_string())
    );
}
