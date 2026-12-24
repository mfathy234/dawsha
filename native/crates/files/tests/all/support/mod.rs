//! Shared test helpers: temp folders under the system temp dir, named with the process id, never the real home or data folder.

use dawsha_git::real_path;
use std::fs;
use std::path::{Path, PathBuf};
use std::process::Command;

/// A fresh, empty folder for one test, canonical so Windows short names compare equal to long ones.
pub fn temp_folder(name: &str) -> PathBuf {
    let base = std::env::temp_dir().join(format!("dawsha-files-{name}-{}", unique()));
    let _ = fs::remove_dir_all(&base);
    fs::create_dir_all(&base).expect("temp folder should be created");
    real_path(&base).expect("temp folder should resolve")
}

/// Writes a file under `root`, creating its folders.
pub fn write(root: &Path, rel: &str, text: &str) {
    let full = root.join(rel);
    if let Some(parent) = full.parent() {
        fs::create_dir_all(parent).expect("parent folder should be created");
    }
    fs::write(full, text).expect("file should be written");
}

/// A git repository with one committed file, for the tests that need git's view of a folder.
pub fn make_repo(name: &str) -> PathBuf {
    let root = temp_folder(name);
    git(&root, &["init", "-q"]);
    git(&root, &["config", "user.email", "tests@example.invalid"]);
    git(&root, &["config", "user.name", "Tests"]);
    write(&root, "tracked.txt", "tracked\n");
    git(&root, &["add", "tracked.txt"]);
    git(&root, &["commit", "-q", "-m", "first"]);
    root
}

/// Runs git in `root` and asserts it succeeded.
pub fn git(root: &Path, args: &[&str]) {
    let status = Command::new("git")
        .args(args)
        .current_dir(root)
        .status()
        .expect("git should run");
    assert!(status.success(), "git {args:?} failed");
}

/// Process id plus a counter: tests in this one program run side by side.
pub fn unique() -> String {
    static NEXT: std::sync::atomic::AtomicUsize = std::sync::atomic::AtomicUsize::new(0);
    let next = NEXT.fetch_add(1, std::sync::atomic::Ordering::Relaxed);
    format!("{}-{next}", std::process::id())
}
