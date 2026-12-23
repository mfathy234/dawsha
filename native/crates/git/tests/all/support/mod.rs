use std::fs;
use std::path::{Path, PathBuf};
use std::process::Command;

/// A fresh folder under the system temp folder, named with the process id so parallel runs do not collide.
pub fn temp_folder(name: &str) -> PathBuf {
    let folder = std::env::temp_dir().join(format!("dawsha-git-{name}-{}", unique()));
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

/// A plain git repository with one commit holding `a.txt`.
pub fn make_plain_repo(name: &str) -> PathBuf {
    let repo = temp_folder(name).join("app");
    fs::create_dir_all(&repo).expect("repo folder should be created");
    git(&repo, &["init", "-q", "-b", "main"]);
    fs::write(repo.join("a.txt"), "x\n").expect("write a.txt");
    git(&repo, &["add", "."]);
    git(&repo, &["commit", "-q", "-m", "first"]);
    repo
}

/// Process id plus a counter: tests in this one program run side by side.
pub fn unique() -> String {
    static NEXT: std::sync::atomic::AtomicUsize = std::sync::atomic::AtomicUsize::new(0);
    let next = NEXT.fetch_add(1, std::sync::atomic::Ordering::Relaxed);
    format!("{}-{next}", std::process::id())
}
