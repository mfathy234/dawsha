//! Tests confined Git file attribution with temporary repositories.

use dawsha_agents::inventory::{CommandWindow, SessionCommit};
use dawsha_desktop::app::inventory_service::read_git_files;
use std::process::Command;

#[test]
fn reads_exact_commits_across_repositories_and_recent_uncommitted_files() {
    let base = std::env::temp_dir().join(format!("dawsha-git-files-{}", std::process::id()));
    let _ = std::fs::remove_dir_all(&base);
    let first = base.join("first");
    let second = base.join("second");
    make_repo(&first);
    make_repo(&second);
    commit_file(&first, "tracked.txt", "baseline");
    commit_file(&first, "committed.txt", "first commit");
    commit_file(&second, "other.txt", "second commit");
    let first_sha = git_output(&first, &["rev-parse", "HEAD"]).expect("read first commit id");
    let second_sha = git_output(&second, &["rev-parse", "HEAD"]).expect("read second commit id");
    std::fs::write(first.join("tracked.txt"), "edited during session")
        .expect("edit tracked file during session");
    std::fs::write(first.join("generated عربي.txt"), "generated")
        .expect("write generated Arabic filename");
    let now = now_ms();
    let files = read_git_files(
        &first.to_string_lossy(),
        &[CommandWindow {
            started_at_ms: now.saturating_sub(5_000),
            ended_at_ms: now.saturating_add(5_000),
            cwd: first.to_string_lossy().into_owned(),
        }],
        &[
            SessionCommit {
                at_ms: now,
                cwd: first.to_string_lossy().into_owned(),
                sha: first_sha,
            },
            SessionCommit {
                at_ms: now,
                cwd: second.to_string_lossy().into_owned(),
                sha: second_sha,
            },
        ],
    );
    assert_eq!(files.len(), 4);
    assert!(files
        .iter()
        .any(|file| file.created && file.path.ends_with("committed.txt")));
    assert!(files
        .iter()
        .any(|file| file.created && file.path.ends_with("other.txt")));
    assert!(files
        .iter()
        .any(|file| !file.created && file.path.ends_with("tracked.txt")));
    assert!(files
        .iter()
        .any(|file| file.created && file.path.ends_with("generated عربي.txt")));
    let _ = std::fs::remove_dir_all(base);
}

#[test]
fn ignores_missing_paths_and_commands_outside_the_write_window() {
    let root = std::env::temp_dir().join(format!("dawsha-git-window-{}", std::process::id()));
    let _ = std::fs::remove_dir_all(&root);
    make_repo(&root);
    std::fs::write(root.join("after.txt"), "later").expect("write temporary file");
    let now = now_ms();
    let files = read_git_files(
        &root.to_string_lossy(),
        &[CommandWindow {
            started_at_ms: now.saturating_sub(60_000),
            ended_at_ms: now.saturating_sub(30_000),
            cwd: root.to_string_lossy().into_owned(),
        }],
        &[],
    );
    assert!(files.is_empty());
    let missing = read_git_files("C:\\missing\\project", &[], &[]);
    assert!(missing.is_empty());
    let _ = std::fs::remove_dir_all(root);
}

fn make_repo(root: &std::path::Path) {
    std::fs::create_dir_all(root).expect("create temporary repository folder");
    assert!(matches!(
        Command::new("git").arg("init").arg("-q").arg(root).status(),
        Ok(status) if status.success()
    ));
    assert!(
        matches!(git(root, &["config", "user.name", "Dawsha Test"]), Ok(status) if status.success())
    );
    assert!(
        matches!(git(root, &["config", "user.email", "test@example.invalid"]), Ok(status) if status.success())
    );
}

fn commit_file(root: &std::path::Path, name: &str, message: &str) {
    std::fs::write(root.join(name), message).expect("write temporary committed file");
    assert!(matches!(git(root, &["add", name]), Ok(status) if status.success()));
    assert!(matches!(git(root, &["commit", "-qm", message]), Ok(status) if status.success()));
}

fn git(root: &std::path::Path, args: &[&str]) -> std::io::Result<std::process::ExitStatus> {
    Command::new("git").arg("-C").arg(root).args(args).status()
}

fn git_output(root: &std::path::Path, args: &[&str]) -> Result<String, String> {
    let output = Command::new("git").arg("-C").arg(root).args(args).output();
    let output = output.map_err(|_| "Git could not read the temporary commit id.".to_string())?;
    if !output.status.success() {
        return Err("Git could not read the temporary commit id.".to_string());
    }
    Ok(String::from_utf8_lossy(&output.stdout).trim().to_string())
}

fn now_ms() -> i64 {
    let millis = std::time::SystemTime::now()
        .duration_since(std::time::UNIX_EPOCH)
        .map_or(0, |value| value.as_millis());
    i64::try_from(millis).unwrap_or(i64::MAX)
}
