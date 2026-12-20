use dawsha_turns::checkpoints::checkpoint_ref;
use dawsha_turns::files::{as_added_diff, as_removed_diff, inspect_files, turn_file_diff};
use std::fs;
use std::path::{Path, PathBuf};
use std::process::Command;

const SESSION: &str = "sess-1";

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
    reference: String,
}

impl Drop for Repo {
    fn drop(&mut self) {
        let _ = fs::remove_dir_all(self.root.parent().unwrap_or(&self.root));
    }
}

fn repo(name: &str) -> Repo {
    let base =
        std::env::temp_dir().join(format!("dawsha-turns-files-{}-{name}", std::process::id()));
    let _ = fs::remove_dir_all(&base);
    fs::create_dir_all(&base).expect("base");
    let base = long_path(base);
    let root = base.join("repo");
    fs::create_dir_all(root.join("src")).expect("dirs");
    git(&root, &["init", "-q"]);
    fs::write(root.join("src").join("a.ts"), "one\ntwo\nthree\n").expect("write");
    fs::write(root.join("gone.ts"), "bye\n").expect("write");
    git(&root, &["add", "-A"]);
    git(&root, &["commit", "-q", "-m", "base"]);
    let reference = checkpoint_ref(SESSION, "0123456789abcdef").expect("ref");
    git(&root, &["update-ref", &reference, "HEAD"]);
    fs::write(root.join("src").join("a.ts"), "one\n2\nthree\nfour\n").expect("write");
    fs::write(root.join("fresh.ts"), "new file\n").expect("write");
    fs::remove_file(root.join("gone.ts")).expect("remove");
    Repo { root, reference }
}

fn text(repo: &Repo) -> String {
    repo.root.to_string_lossy().into_owned()
}

#[test]
fn compares_the_checkpoint_with_the_file_now() {
    let repo = repo("compare");
    let diff = turn_file_diff(&text(&repo), SESSION, &repo.reference, "src/a.ts").expect("diff");
    assert!(diff.text.contains("-two"));
    assert!(diff.text.contains("+2"));
    assert!(diff.text.contains("+four"));
    assert!(diff.mtime_ms.unwrap_or(0.0) > 0.0);
    assert!(!diff.gone);
}

#[test]
fn shows_a_created_file_as_added_and_a_deleted_one_as_removed() {
    let repo = repo("created");
    let created =
        turn_file_diff(&text(&repo), SESSION, &repo.reference, "fresh.ts").expect("created");
    assert!(created.text.contains("+new file"));
    let removed =
        turn_file_diff(&text(&repo), SESSION, &repo.reference, "gone.ts").expect("removed");
    assert!(removed.gone);
    assert!(removed.text.contains("-bye"));
}

#[test]
fn accepts_an_absolute_path_inside_the_repository() {
    let repo = repo("absolute");
    let absolute = repo
        .root
        .join("src")
        .join("a.ts")
        .to_string_lossy()
        .into_owned();
    assert!(turn_file_diff(&text(&repo), SESSION, &repo.reference, &absolute).is_ok());
}

#[test]
fn refuses_a_bad_checkpoint_a_path_outside_and_a_missing_snapshot() {
    let repo = repo("refuse");
    assert_eq!(
        turn_file_diff(&text(&repo), SESSION, "refs/heads/main", "src/a.ts").unwrap_err(),
        "Invalid checkpoint."
    );
    assert!(turn_file_diff(&text(&repo), SESSION, &repo.reference, "../outside.txt").is_err());
    let missing = checkpoint_ref(SESSION, "fedcba9876543210").expect("ref");
    assert_eq!(
        turn_file_diff(&text(&repo), SESSION, &missing, "src/a.ts").unwrap_err(),
        "Checkpoint no longer exists."
    );
}

#[test]
fn refuses_a_folder_that_is_not_a_repository() {
    let base =
        std::env::temp_dir().join(format!("dawsha-turns-files-{}-plain", std::process::id()));
    fs::create_dir_all(&base).expect("dir");
    let folder = base.to_string_lossy().into_owned();
    let reference = checkpoint_ref(SESSION, "0123456789abcdef").expect("ref");
    let refused = turn_file_diff(&folder, SESSION, &reference, "a.txt");
    let _ = fs::remove_dir_all(&base);
    assert_eq!(refused.unwrap_err(), "This folder is not a git repository.");
}

#[test]
fn inspect_reports_each_inside_path_with_its_saved_time_and_skips_outside_ones() {
    let repo = repo("inspect");
    let paths = vec![
        "src/a.ts".to_string(),
        "gone.ts".to_string(),
        "../x".to_string(),
        "مستند/ملف.txt".to_string(),
    ];
    let found = inspect_files(&text(&repo), &paths);
    assert_eq!(found["src/a.ts"].rel, "src/a.ts");
    assert!(found["src/a.ts"].mtime_ms.is_some());
    assert_eq!(found["gone.ts"].mtime_ms, None);
    assert!(!found.contains_key("../x"));
    assert_eq!(found["مستند/ملف.txt"].rel, "مستند/ملف.txt");
}

#[test]
fn inspect_returns_nothing_outside_a_repository() {
    let base = std::env::temp_dir().join(format!("dawsha-turns-files-{}-none", std::process::id()));
    fs::create_dir_all(&base).expect("dir");
    let found = inspect_files(&base.to_string_lossy(), &["a.txt".to_string()]);
    let _ = fs::remove_dir_all(&base);
    assert!(found.is_empty());
}

#[test]
fn added_and_removed_diffs_list_every_line() {
    assert_eq!(
        as_added_diff("n.txt", "a\nb\n"),
        "--- /dev/null\n+++ b/n.txt\n@@ -0,0 +1,2 @@\n+a\n+b"
    );
    assert_eq!(
        as_removed_diff("n.txt", "a\n"),
        "--- a/n.txt\n+++ /dev/null\n@@ -1,1 +0,0 @@\n-a"
    );
    assert_eq!(
        as_added_diff("e.txt", ""),
        "--- /dev/null\n+++ b/e.txt\n@@ -0,0 +1,0 @@"
    );
}

/// The folder's real long path: CI temp folders can be 8.3 short names (RUNNER~1), which
/// git and canonical-path checks report in their long form.
fn long_path(path: std::path::PathBuf) -> std::path::PathBuf {
    let real = std::fs::canonicalize(&path).expect("the folder's real path");
    let text = real.to_string_lossy();
    match text.strip_prefix(r"\\?\") {
        Some(plain) => std::path::PathBuf::from(plain),
        None => real.clone(),
    }
}
