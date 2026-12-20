#![allow(dead_code)]

use std::fs::{self, File};
use std::path::{Path, PathBuf};
use std::process::Command;
use std::time::{Duration, SystemTime};

/// A fresh folder under the system temp folder, named with the process id so parallel runs do not collide.
pub fn temp_folder(name: &str) -> PathBuf {
    let folder =
        std::env::temp_dir().join(format!("dawsha-workspace-{name}-{}", std::process::id()));
    let _ = fs::remove_dir_all(&folder);
    fs::create_dir_all(&folder).expect("temp folder should be created");
    long_path(folder)
}

/// Runs git with a test identity and returns its trimmed stdout; a failing command fails the test.
pub fn git(cwd: &Path, args: &[&str]) -> String {
    let output = Command::new("git")
        .args([
            "-c",
            "core.autocrlf=false",
            "-c",
            "user.name=Test User",
            "-c",
            "user.email=test@example.invalid",
        ])
        .args(args)
        .current_dir(cwd)
        .output()
        .expect("git should run");
    assert!(
        output.status.success(),
        "git {args:?} failed: {}",
        String::from_utf8_lossy(&output.stderr)
    );
    String::from_utf8_lossy(&output.stdout).trim().to_string()
}

/// A repository with a committed `src/a.ts`, `src/b.ts` and `README.md`, and `dist/` ignored.
pub fn make_repo(name: &str) -> PathBuf {
    let repo = temp_folder(name).join("acme-web");
    fs::create_dir_all(repo.join("src")).expect("repo folder should be created");
    git(&repo, &["init", "-q", "-b", "main"]);
    fs::write(repo.join(".gitignore"), "dist/\n").expect("write .gitignore");
    fs::write(repo.join("src").join("a.ts"), "one\n").expect("write a.ts");
    fs::write(repo.join("src").join("b.ts"), "one\n").expect("write b.ts");
    fs::write(repo.join("README.md"), "hello\n").expect("write README.md");
    git(&repo, &["add", "."]);
    git(&repo, &["commit", "-q", "-m", "first"]);
    repo
}

/// Sets a file's modification time to `ms_ago` milliseconds in the past.
pub fn set_mtime_ms_ago(path: &Path, ms_ago: u64) {
    let when = SystemTime::now() - Duration::from_millis(ms_ago);
    File::options()
        .write(true)
        .open(path)
        .and_then(|file| file.set_modified(when))
        .expect("mtime should be set");
}

/// Sets a file's modification time to `ms_ahead` milliseconds in the future.
pub fn set_mtime_ms_ahead(path: &Path, ms_ahead: u64) {
    let when = SystemTime::now() + Duration::from_millis(ms_ahead);
    File::options()
        .write(true)
        .open(path)
        .and_then(|file| file.set_modified(when))
        .expect("mtime should be set");
}

/// The modification time of a file in milliseconds since the Unix epoch, as the workspace reports it.
pub fn mtime_of(path: &Path) -> f64 {
    let elapsed = fs::metadata(path)
        .and_then(|info| info.modified())
        .expect("mtime should be readable")
        .duration_since(SystemTime::UNIX_EPOCH)
        .expect("mtime after epoch");
    elapsed.as_secs_f64() * 1000.0
}

/// Links `link` to the folder `target`: a symlink on Unix, a junction on Windows (which needs no privilege).
pub fn link_dir(target: &Path, link: &Path) {
    #[cfg(unix)]
    std::os::unix::fs::symlink(target, link).expect("symlink should be created");
    #[cfg(windows)]
    {
        let status = Command::new("cmd")
            .args(["/C", "mklink", "/J"])
            .arg(link)
            .arg(target)
            .status()
            .expect("mklink should run");
        assert!(status.success(), "mklink /J failed");
    }
}

/// Writes a file in `cwd` and commits it, with the file name in the message.
pub fn commit_file(cwd: &Path, name: &str, text: &str) {
    fs::write(cwd.join(name), text).expect("file should be written");
    git(cwd, &["add", "."]);
    git(cwd, &["commit", "-q", "-m", &format!("add {name}")]);
}

/// A repository with one commit on `main`, pushed to a bare `origin` whose default branch is set. Returns (repo, origin).
pub fn repo_with_origin(name: &str) -> (PathBuf, PathBuf) {
    let root = temp_folder(name);
    let origin = root.join("origin.git");
    let repo = root.join("repo");
    fs::create_dir_all(&origin).expect("origin folder should be created");
    fs::create_dir_all(&repo).expect("repo folder should be created");
    git(&origin, &["init", "-q", "--bare", "-b", "main"]);
    git(&repo, &["init", "-q", "-b", "main"]);
    fs::write(repo.join(".gitignore"), "node_modules\nbuild\ndata\n").expect("write .gitignore");
    commit_file(&repo, "a.txt", "one\n");
    let origin_text = origin.to_string_lossy().into_owned();
    git(&repo, &["remote", "add", "origin", &origin_text]);
    git(&repo, &["push", "-q", "-u", "origin", "main"]);
    git(&repo, &["remote", "set-head", "origin", "main"]);
    (repo, origin)
}

/// Adds a linked worktree `repo-<name>` on a new branch `feature/<name>` from HEAD, and returns its folder.
pub fn add_worktree(repo: &Path, name: &str) -> PathBuf {
    let tree = repo
        .parent()
        .expect("repo has a parent")
        .join(format!("repo-{name}"));
    let branch = format!("feature/{name}");
    let tree_text = tree.to_string_lossy().into_owned();
    git(
        repo,
        &["worktree", "add", "-q", "-b", &branch, &tree_text, "HEAD"],
    );
    tree
}

/// The local branch names of a repository, one per line.
pub fn branch_names(repo: &Path) -> String {
    git(repo, &["branch", "--format=%(refname:short)"])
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
