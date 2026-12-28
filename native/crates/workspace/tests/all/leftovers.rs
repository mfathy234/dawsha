//! Leftovers against temporary repositories: what is locked, and what a delete may touch.

use crate::common::{add_worktree, commit_file, git, link_dir, repo_with_origin};
use dawsha_workspace::leftovers::{delete_leftover, list_leftovers, InUse, LeftKind, Listing};
use std::fs;
use std::path::Path;
use std::sync::Mutex;

fn look(repo: &Path, in_use: &InUse) -> Listing {
    let projects = [repo.to_string_lossy().into_owned()];
    list_leftovers(&projects, in_use, false, None)
}

#[test]
fn work_that_exists_nowhere_else_is_locked() {
    let (repo, _origin) = repo_with_origin("lo-locks");
    add_worktree(&repo, "merged");
    let dirty = add_worktree(&repo, "dirty");
    fs::write(dirty.join("draft.txt"), "x\n").expect("write draft");
    let unpushed = add_worktree(&repo, "unpushed");
    commit_file(&unpushed, "work.txt", "work\n");
    let open = add_worktree(&repo, "open");
    let in_use = InUse {
        sessions: vec![open.join("src").to_string_lossy().into_owned()],
        ..InUse::default()
    };
    git(&repo, &["branch", "done"]);
    git(&repo, &["checkout", "-q", "-b", "side"]);
    commit_file(&repo, "side.txt", "side\n");
    git(&repo, &["checkout", "-q", "main"]);

    let items = look(&repo, &in_use).items;
    let locked = |branch: &str| {
        let item = items.iter().find(|item| item.branch == branch);
        item.expect("listed").lock.clone()
    };
    assert_eq!(locked("feature/merged"), None);
    assert_eq!(
        locked("feature/dirty").as_deref(),
        Some("1 file not saved anywhere else")
    );
    assert_eq!(
        locked("feature/unpushed").as_deref(),
        Some("1 commit not saved anywhere else")
    );
    assert_eq!(
        locked("feature/open").as_deref(),
        Some("A session is open in it")
    );
    let branches: Vec<&str> = items
        .iter()
        .filter(|item| item.kind == LeftKind::Branch)
        .map(|item| item.branch.as_str())
        .collect();
    assert_eq!(branches, ["done"]);
}

#[test]
fn a_junction_in_a_build_folder_is_removed_and_its_target_survives() {
    let (repo, _origin) = repo_with_origin("lo-junction");
    fs::write(repo.join(".gitignore"), "target/\n").expect("ignore");
    fs::write(repo.join("Cargo.toml"), "[package]\n").expect("manifest");
    let outside = repo.parent().expect("parent").join("precious");
    fs::create_dir_all(&outside).expect("outside");
    fs::write(outside.join("keep.txt"), "keep\n").expect("keep");
    fs::create_dir_all(repo.join("target")).expect("target");
    fs::write(repo.join("target").join("out.bin"), "built").expect("output");
    link_dir(&outside, &repo.join("target").join("linked"));
    fs::create_dir_all(repo.join("bin")).expect("bin without a project file");

    let listing = look(&repo, &InUse::default());
    let builds: Vec<_> = listing
        .items
        .iter()
        .filter(|item| item.kind == LeftKind::Build)
        .collect();
    assert_eq!(builds.len(), 1);
    let log = repo.parent().expect("parent").join("log.txt");
    delete_leftover(builds[0], &Mutex::default(), &log).expect("deleted");
    assert!(!repo.join("target").exists());
    assert!(outside.join("keep.txt").exists());
}

#[test]
fn a_change_between_the_question_and_the_delete_skips_the_item() {
    let (repo, _origin) = repo_with_origin("lo-change");
    let tree = add_worktree(&repo, "later");
    let asked = look(&repo, &InUse::default()).items;
    let item = asked
        .iter()
        .find(|item| item.kind == LeftKind::Worktree)
        .expect("listed");
    assert!(item.safe);
    fs::write(tree.join("new.txt"), "x\n").expect("write");
    let log = repo.parent().expect("parent").join("log.txt");
    let skipped = delete_leftover(item, &Mutex::default(), &log);
    assert_eq!(skipped, Err("1 file not saved anywhere else.".to_string()));
    assert!(tree.join("new.txt").exists());
}

#[test]
fn an_ignored_file_locks_a_worktree_unless_the_main_checkout_holds_the_same_one() {
    let (repo, _origin) = repo_with_origin("lo-ignored");
    fs::write(repo.join(".worktreeinclude"), "data/*\n").expect("include");
    let file = |root: &Path, folder: &str, text: &str| {
        fs::create_dir_all(root.join(folder)).expect("folder");
        fs::write(root.join(folder).join("x.txt"), text).expect("file");
    };
    file(&repo, "data", "main\n");
    file(&add_worktree(&repo, "same"), "data", "main\n");
    file(&add_worktree(&repo, "changed"), "data", "mine\n");
    file(&add_worktree(&repo, "built"), "build", "out\n");
    git(&repo, &["config", "status.showUntrackedFiles", "no"]);

    let items = look(&repo, &InUse::default()).items;
    let locked = |branch: &str| {
        let item = items.iter().find(|item| item.branch == branch);
        item.expect("listed").lock.clone()
    };
    assert_eq!(locked("feature/same"), None);
    assert!(locked("feature/changed")
        .expect("kept")
        .contains("data/x.txt"));
    assert!(locked("feature/built")
        .expect("kept")
        .contains("build/x.txt"));
}

#[test]
fn a_missing_detached_worktree_is_locked_when_only_it_holds_its_commits() {
    let (repo, _origin) = repo_with_origin("lo-missing");
    let detached = |name: &str| {
        let tree = repo.parent().expect("parent").join(name);
        let path = tree.to_string_lossy().into_owned();
        git(&repo, &["worktree", "add", "-q", "--detach", &path]);
        tree
    };
    let empty = detached("empty");
    let alone = detached("alone");
    commit_file(&alone, "work.txt", "work\n");
    fs::remove_dir_all(&empty).expect("remove");
    fs::remove_dir_all(&alone).expect("remove");

    let items = look(&repo, &InUse::default()).items;
    let found = |name: &str| items.iter().find(|item| item.name == name).expect("listed");
    assert_eq!(
        found("alone").lock.as_deref(),
        Some("1 commit not saved anywhere else")
    );
    assert_eq!(found("empty").lock, None);
    assert!(!found("empty").safe);
}

#[test]
fn a_session_opened_after_the_list_was_made_stops_the_delete() {
    let (repo, _origin) = repo_with_origin("lo-opened");
    let tree = add_worktree(&repo, "opened");
    let asked = look(&repo, &InUse::default()).items;
    let item = asked
        .iter()
        .find(|item| item.kind == LeftKind::Worktree)
        .expect("listed");
    let live = Mutex::new(InUse {
        sessions: vec![tree.to_string_lossy().into_owned()],
        ..InUse::default()
    });
    let log = repo.parent().expect("parent").join("log.txt");
    let skipped = delete_leftover(item, &live, &log);
    assert_eq!(skipped, Err("A session is open in it.".to_string()));
    assert!(tree.join("a.txt").exists());
}

#[test]
fn an_edit_git_is_told_to_overlook_locks_the_worktree() {
    let (repo, _origin) = repo_with_origin("lo-skip");
    let tree = add_worktree(&repo, "skipped");
    git(&tree, &["update-index", "--skip-worktree", "a.txt"]);
    fs::write(tree.join("a.txt"), "mine\n").expect("edit");

    let items = look(&repo, &InUse::default()).items;
    let item = items.iter().find(|item| item.branch == "feature/skipped");
    assert_eq!(
        item.expect("listed").lock.as_deref(),
        Some("Has files Git is told to ignore changes in")
    );
}

#[cfg(windows)]
#[test]
fn a_worktree_on_a_missing_drive_is_not_taken_for_gone() {
    let (repo, _origin) = repo_with_origin("lo-drive");
    add_worktree(&repo, "away");
    let drive = ('D'..='Z')
        .rev()
        .find(|letter| !Path::new(&format!("{letter}:/")).exists())
        .expect("a free drive letter");
    let record = repo.join(".git/worktrees/repo-away/gitdir");
    fs::write(record, format!("{drive}:/gone/repo-away/.git\n")).expect("move");

    let items = look(&repo, &InUse::default()).items;
    let item = items.iter().find(|item| item.branch == "feature/away");
    assert_eq!(
        item.expect("listed").lock.as_deref(),
        Some("Its drive is not connected")
    );
}
