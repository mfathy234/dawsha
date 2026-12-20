mod common;

use common::{git, make_repo, temp_folder};
use dawsha_workspace::{file_against_base, merge_base, BaseReason};
use std::fs;

#[test]
fn returns_the_committed_text_next_to_the_working_copy_and_null_for_a_new_file() {
    let repo = make_repo("base-edit");
    let text = repo.to_string_lossy().into_owned();
    git(&repo, &["checkout", "-q", "-b", "feature"]);
    fs::write(repo.join("src").join("a.ts"), "one\ntwo\n").expect("edit");
    git(&repo, &["commit", "-q", "-am", "edit"]);
    fs::write(repo.join("src").join("a.ts"), "one\ntwo\nthree\n").expect("edit again");
    fs::write(repo.join("src").join("new.ts"), "fresh\n").expect("new file");

    let edited = file_against_base(&text, "src/a.ts").expect("base should read");
    assert_eq!(edited.base.as_deref(), Some("one\n"));
    assert_eq!(edited.text, "one\ntwo\nthree\n");
    assert!(!edited.deleted);
    assert_eq!(edited.reason, None);

    let added = file_against_base(&text, "src/new.ts").expect("new file should read");
    assert_eq!(added.base, None);
    assert_eq!(added.text, "fresh\n");
    assert!(file_against_base(&text, "../x").is_err());
}

#[test]
fn returns_the_base_text_next_to_an_empty_file_for_a_deleted_file() {
    let repo = make_repo("base-deleted");
    let text = repo.to_string_lossy().into_owned();
    fs::remove_file(repo.join("src").join("b.ts")).expect("delete");
    let deleted = file_against_base(&text, "src/b.ts").expect("deleted should resolve");
    assert_eq!(deleted.base.as_deref(), Some("one\n"));
    assert_eq!(deleted.text, "");
    assert!(deleted.deleted);
    assert!(file_against_base(&text, "src/never.ts").is_err());
}

#[test]
fn says_there_is_no_base_outside_git() {
    let dir = temp_folder("base-nogit");
    fs::write(dir.join("a.txt"), "x\n").expect("file");
    let read = file_against_base(&dir.to_string_lossy(), "a.txt").expect("file should read");
    assert_eq!(read.base, None);
    assert_eq!(read.text, "x\n");
    assert_eq!(read.reason, Some(BaseReason::NoRepo));
}

#[test]
fn falls_back_to_head_when_the_repository_has_no_main_branch() {
    let repo = make_repo("base-trunk");
    git(&repo, &["branch", "-m", "main", "trunk"]);
    assert_eq!(merge_base(&repo).as_deref(), Some("HEAD"));
    let text = repo.to_string_lossy().into_owned();
    let read = file_against_base(&text, "README.md").expect("file should read");
    assert_eq!(read.base.as_deref(), Some("hello\n"));
    assert_eq!(read.text, "hello\n");
}

#[test]
fn has_no_merge_base_in_a_repository_without_commits() {
    let dir = temp_folder("base-empty").join("empty");
    fs::create_dir_all(&dir).expect("folder");
    git(&dir, &["init", "-q", "-b", "main"]);
    assert_eq!(merge_base(&dir), None);
}
