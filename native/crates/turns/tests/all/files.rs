use dawsha_turns::checkpoints::checkpoint_ref;
use dawsha_turns::files::{inspect_files, turn_file_diff};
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
