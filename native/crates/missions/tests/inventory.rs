//! Planning inventory: only a registered repository root with a commit is read, and only its committed, allowed files are listed.

mod common;

use common::temp_folder;
use dawsha_missions::inventory::{read_inventory, ProjectRef};
use std::path::Path;
use std::process::Command;

fn git(repo: &Path, args: &[&str]) -> String {
    let output = Command::new("git")
        .args([
            "-c",
            "user.name=Fixture",
            "-c",
            "user.email=test@example.org",
        ])
        .args(args)
        .current_dir(repo)
        .output()
        .expect("git runs");
    assert!(
        output.status.success(),
        "git {args:?}: {}",
        String::from_utf8_lossy(&output.stderr)
    );
    String::from_utf8_lossy(&output.stdout).trim().to_string()
}

#[test]
fn reads_a_pinned_commit_only_from_an_explicitly_configured_root() {
    let dir = temp_folder("inventory");
    let repo = dir.join("project");
    std::fs::create_dir_all(repo.join("src")).unwrap();
    git(&repo, &["init", "-q", "-b", "main"]);
    std::fs::write(repo.join("src").join("missions.ts"), "export {}\n").unwrap();
    std::fs::write(repo.join(".env"), "SECRET=1\n").unwrap();
    git(&repo, &["add", "."]);
    git(&repo, &["commit", "-qm", "initial"]);
    let projects = vec![ProjectRef {
        id: "here".into(),
        folder: repo.clone(),
    }];
    assert!(read_inventory(&projects, "../").is_err());
    let snapshot = read_inventory(&projects, "here").expect("registered repository reads");
    assert_eq!(snapshot.head.len(), 40);
    assert!(snapshot.head.chars().all(|c| c.is_ascii_hexdigit()));
    assert!(snapshot.files.contains(&"src/missions.ts".to_string()));
    assert!(!snapshot.files.iter().any(|f| f == ".env"));
    let nested = vec![ProjectRef {
        id: "nested".into(),
        folder: repo.join("src"),
    }];
    assert_eq!(
        read_inventory(&nested, "nested").unwrap_err(),
        "Choose the repository root."
    );
    let _ = std::fs::remove_dir_all(dir);
}
