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
    folder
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
