use dawsha_turns::checkpoint_store::{list_checkpoints, restore_checkpoint, CheckpointStore};
use dawsha_turns::checkpoints::{checkpoint_key, checkpoint_ref, undo_ref};
use dawsha_turns::rewind::apply_checkpoint_to_worktree;
use std::fs;
use std::path::{Path, PathBuf};
use std::process::Command;

const SESSION: &str = "sess-1";
const MESSAGE: &str = "msg-1";

fn git(root: &Path, args: &[&str]) -> String {
    let output = Command::new("git")
        .args(args)
        .current_dir(root)
        .env("GIT_AUTHOR_NAME", "t")
        .env("GIT_AUTHOR_EMAIL", "t@t")
        .env("GIT_COMMITTER_NAME", "t")
        .env("GIT_COMMITTER_EMAIL", "t@t")
        .output()
        .expect("git runs");
    assert!(output.status.success(), "git {args:?} failed");
    String::from_utf8_lossy(&output.stdout).into_owned()
}

struct Repo {
    root: PathBuf,
}

impl Drop for Repo {
    fn drop(&mut self) {
        let _ = fs::remove_dir_all(self.root.parent().unwrap_or(&self.root));
    }
}

fn repo(name: &str) -> Repo {
    let base =
        std::env::temp_dir().join(format!("dawsha-turns-store-{}-{name}", std::process::id()));
    let _ = fs::remove_dir_all(&base);
    let root = base.join("repo");
    fs::create_dir_all(root.join("src")).expect("dirs");
    git(&root, &["init", "-q"]);
    git(&root, &["config", "core.autocrlf", "false"]);
    fs::write(root.join("src").join("a.ts"), "one\ntwo\n").expect("write");
    fs::write(root.join("gone.ts"), "bye\n").expect("write");
    fs::write(root.join(".gitignore"), "*.log\n").expect("write");
    git(&root, &["add", "-A"]);
    git(&root, &["commit", "-q", "-m", "base"]);
    Repo { root }
}

fn text(path: &Path) -> String {
    path.to_string_lossy().into_owned()
}

fn paths(list: &[&str]) -> Vec<String> {
    list.iter().map(|item| item.to_string()).collect()
}

fn checkpoint_after_prepare(repo: &Repo, store: &mut CheckpointStore, message: &str) -> String {
    assert!(store
        .prepare_checkpoint(&text(&repo.root), SESSION)
        .expect("prepare"));
    fs::write(repo.root.join("src").join("a.ts"), "changed\n").expect("write");
    fs::write(repo.root.join("fresh.ts"), "new\n").expect("write");
    fs::remove_file(repo.root.join("gone.ts")).expect("remove");
    store
        .store_checkpoint(&text(&repo.root), SESSION, message, 0)
        .expect("store")
        .expect("reference")
}

#[test]
fn checkpoint_key_is_the_first_sixteen_hex_digits_of_sha1() {
    assert_eq!(checkpoint_key(MESSAGE), "04b21047e1112dbf");
    assert_eq!(checkpoint_key(MESSAGE).len(), 16);
}

#[test]
fn stores_the_snapshot_taken_before_the_message_and_lists_it() {
    let repo = repo("store");
    let mut store = CheckpointStore::default();
    let reference = checkpoint_after_prepare(&repo, &mut store, MESSAGE);
    assert_eq!(
        Some(reference.clone()),
        checkpoint_ref(SESSION, &checkpoint_key(MESSAGE))
    );
    let listed = list_checkpoints(&text(&repo.root), SESSION, &paths(&[MESSAGE, "never-sent"]));
    assert_eq!(listed.get(MESSAGE), Some(&reference));
    assert_eq!(listed.len(), 1);
}

#[test]
fn restore_puts_back_changed_files_and_removes_created_ones() {
    let repo = repo("restore");
    let mut store = CheckpointStore::default();
    let reference = checkpoint_after_prepare(&repo, &mut store, MESSAGE);
    let outcome = restore_checkpoint(
        &text(&repo.root),
        SESSION,
        &reference,
        &paths(&["src/a.ts", "fresh.ts", "gone.ts"]),
    )
    .expect("restore");
    assert_eq!(
        fs::read_to_string(repo.root.join("src").join("a.ts")).expect("read"),
        "one\ntwo\n"
    );
    assert!(!repo.root.join("fresh.ts").exists());
    assert_eq!(
        fs::read_to_string(repo.root.join("gone.ts")).expect("read"),
        "bye\n"
    );
    assert!(outcome.skipped.is_empty());
    assert!(outcome.before_undo.is_some());
}

#[test]
fn restore_leaves_files_it_was_not_asked_for_alone() {
    let repo = repo("others");
    let mut store = CheckpointStore::default();
    let reference = checkpoint_after_prepare(&repo, &mut store, MESSAGE);
    restore_checkpoint(
        &text(&repo.root),
        SESSION,
        &reference,
        &paths(&["src/a.ts"]),
    )
    .expect("restore");
    assert_eq!(
        fs::read_to_string(repo.root.join("src").join("a.ts")).expect("read"),
        "one\ntwo\n"
    );
    assert!(repo.root.join("fresh.ts").exists());
    assert!(!repo.root.join("gone.ts").exists());
}

#[test]
fn undo_then_redo_keeps_the_undo_snapshot_numbering_and_takes_no_new_snapshot() {
    let repo = repo("undo");
    let mut store = CheckpointStore::default();
    let reference = checkpoint_after_prepare(&repo, &mut store, MESSAGE);
    let first = restore_checkpoint(
        &text(&repo.root),
        SESSION,
        &reference,
        &paths(&["fresh.ts"]),
    )
    .expect("restore");
    let undo = first.before_undo.expect("undo snapshot");
    assert_eq!(Some(undo.clone()), undo_ref(SESSION, 1));
    assert!(!repo.root.join("fresh.ts").exists());
    let redo =
        restore_checkpoint(&text(&repo.root), SESSION, &undo, &paths(&["fresh.ts"])).expect("redo");
    assert_eq!(redo.before_undo, None);
    assert_eq!(
        fs::read_to_string(repo.root.join("fresh.ts")).expect("read"),
        "new\n"
    );
    let refs = git(
        &repo.root,
        &["for-each-ref", "--format=%(refname)", "refs/dawsha/undo/"],
    );
    assert_eq!(refs.lines().count(), 1);
}

#[test]
fn store_without_a_prepared_snapshot_stores_nothing() {
    let repo = repo("unprepared");
    let mut store = CheckpointStore::default();
    let stored = store
        .store_checkpoint(&text(&repo.root), SESSION, MESSAGE, 0)
        .expect("store");
    assert_eq!(stored, None);
}

#[test]
fn a_snapshot_taken_before_the_previous_message_was_seen_is_not_stored() {
    let repo = repo("late");
    let mut store = CheckpointStore::default();
    store
        .prepare_checkpoint(&text(&repo.root), SESSION)
        .expect("prepare");
    let stored = store
        .store_checkpoint(&text(&repo.root), SESSION, MESSAGE, u64::MAX)
        .expect("store");
    assert_eq!(stored, None);
}

#[test]
fn arabic_message_ids_and_file_names_round_trip() {
    let repo = repo("arabic");
    let mut store = CheckpointStore::default();
    let message = "رسالة-١";
    assert!(store
        .prepare_checkpoint(&text(&repo.root), SESSION)
        .expect("prepare"));
    fs::write(repo.root.join("ملف.ts"), "جديد\n").expect("write");
    let reference = store
        .store_checkpoint(&text(&repo.root), SESSION, message, 0)
        .expect("store")
        .expect("reference");
    restore_checkpoint(&text(&repo.root), SESSION, &reference, &paths(&["ملف.ts"]))
        .expect("restore");
    assert!(!repo.root.join("ملف.ts").exists());
}

#[test]
fn ignored_files_the_reply_created_are_skipped_not_deleted() {
    let repo = repo("ignored");
    let mut store = CheckpointStore::default();
    let reference = checkpoint_after_prepare(&repo, &mut store, MESSAGE);
    fs::write(repo.root.join("debug.log"), "trace\n").expect("write");
    let outcome = restore_checkpoint(
        &text(&repo.root),
        SESSION,
        &reference,
        &paths(&["debug.log"]),
    )
    .expect("restore");
    assert_eq!(outcome.skipped, paths(&["debug.log"]));
    assert!(repo.root.join("debug.log").exists());
}

#[test]
fn rejects_invalid_references_paths_and_folders() {
    let repo = repo("invalid");
    let root = text(&repo.root);
    assert_eq!(
        restore_checkpoint(&root, SESSION, "refs/heads/main", &paths(&["src/a.ts"])),
        Err("Invalid checkpoint.".to_string())
    );
    let reference = checkpoint_ref(SESSION, "0123456789abcdef").expect("ref");
    assert_eq!(
        restore_checkpoint(&root, SESSION, &reference, &paths(&["../outside.ts"])),
        Err("Not a file inside this repository: ../outside.ts".to_string())
    );
    assert!(restore_checkpoint(&root, SESSION, &reference, &paths(&[".git/config"])).is_err());
    assert_eq!(
        restore_checkpoint(&root, SESSION, &reference, &[]),
        Err("No files to restore.".to_string())
    );
    assert_eq!(
        restore_checkpoint(&root, SESSION, &reference, &paths(&["src/a.ts"])),
        Err("Checkpoint no longer exists.".to_string())
    );
    let plain = repo.root.parent().expect("parent").join("plain");
    fs::create_dir_all(&plain).expect("dir");
    assert_eq!(
        restore_checkpoint(&text(&plain), SESSION, &reference, &paths(&["a.ts"])),
        Err("This folder is not a git repository.".to_string())
    );
}

#[test]
fn applying_a_checkpoint_refuses_a_folder_that_is_not_another_worktree() {
    let repo = repo("apply-refused");
    let root = repo.root.to_string_lossy().into_owned();
    let mut store = CheckpointStore::default();
    store.prepare_checkpoint(&root, SESSION).expect("prepare");
    let reference = store
        .store_checkpoint(&root, SESSION, MESSAGE, 0)
        .expect("store")
        .expect("a snapshot");
    fs::write(repo.root.join("src").join("a.ts"), "later\n").expect("write");

    apply_checkpoint_to_worktree(&root, SESSION, &reference, &root)
        .expect_err("the project itself is never overwritten");

    let kept = fs::read_to_string(repo.root.join("src").join("a.ts")).expect("read");
    assert_eq!(kept, "later\n");
}
