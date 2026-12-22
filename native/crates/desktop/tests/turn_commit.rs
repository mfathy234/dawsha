//! "Commit this reply" commits only the ticked files and leaves every other change alone.

use dawsha_desktop::app::turns::commit_paths;
use std::path::Path;
use std::process::Command;

fn git(folder: &Path, args: &[&str]) -> String {
    let output = Command::new("git")
        .arg("-C")
        .arg(folder)
        .args(args)
        .output()
        .expect("git runs");
    assert!(output.status.success(), "git {args:?}");
    String::from_utf8_lossy(&output.stdout).into_owned()
}

#[test]
fn only_the_ticked_files_are_committed() {
    let folder = std::env::temp_dir().join(format!("dawsha-turn-commit-{}", std::process::id()));
    std::fs::create_dir_all(&folder).expect("folder");
    git(&folder, &["init", "-q"]);
    git(&folder, &["config", "user.email", "test@example.invalid"]);
    git(&folder, &["config", "user.name", "Test"]);
    for name in ["ticked.txt", "staged.txt", "a[1].txt"] {
        std::fs::write(folder.join(name), "one").expect("write");
    }
    git(&folder, &["add", "-A"]);
    git(&folder, &["commit", "-q", "-m", "start"]);
    for name in ["ticked.txt", "staged.txt", "a[1].txt"] {
        std::fs::write(folder.join(name), "two").expect("write");
    }
    git(&folder, &["add", "staged.txt"]);
    let path = folder.to_str().expect("path");
    commit_paths(path, &["ticked.txt".into()], "fix: one file").expect("commit");
    let changed = git(&folder, &["status", "--porcelain"]);
    assert!(changed.contains("M  staged.txt"));
    assert!(changed.contains(" M a[1].txt"));
    assert!(!changed.contains("ticked.txt"));
    std::fs::remove_dir_all(&folder).expect("cleanup");
}
