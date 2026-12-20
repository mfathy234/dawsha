mod common;

use common::temp_folder;
use dawsha_git::{repo_root, run_git, QUICK_TIMEOUT};
use std::fs;
use std::process::Command;
use std::time::Duration;

#[test]
fn runs_git_init_in_a_temp_folder_and_finds_its_root() {
    let folder = temp_folder("process-init");
    let status = Command::new("git")
        .args(["init", "-q"])
        .current_dir(&folder)
        .status();
    assert!(status.is_ok_and(|status| status.success()));
    let root = repo_root(&folder.to_string_lossy()).expect("a repository root");
    assert!(root.ends_with(
        &folder
            .file_name()
            .expect("name")
            .to_string_lossy()
            .into_owned()
    ));
    let inside = run_git(
        &folder,
        &["rev-parse", "--is-inside-work-tree"],
        Duration::from_secs(3),
    )
    .expect("inside");
    assert_eq!(String::from_utf8_lossy(&inside.stdout).trim(), "true");
}

#[test]
fn reads_output_larger_than_a_pipe_buffer_without_stalling() {
    let folder = temp_folder("process-large");
    Command::new("git")
        .args(["init", "-q"])
        .current_dir(&folder)
        .status()
        .expect("init");
    let message = folder.join("message.txt");
    fs::write(&message, "x".repeat(300_000)).expect("message");
    let commit = Command::new("git")
        .args([
            "-c",
            "user.name=Test User",
            "-c",
            "user.email=test@example.invalid",
            "commit",
            "-q",
            "--allow-empty",
            "-F",
        ])
        .arg(&message)
        .current_dir(&folder)
        .status();
    assert!(commit.is_ok_and(|status| status.success()));
    let output = run_git(&folder, &["log", "-1", "--format=%B"], QUICK_TIMEOUT).expect("log");
    assert!(output.stdout.len() >= 300_000);
}

#[test]
fn a_failing_command_gives_its_first_error_text() {
    let folder = temp_folder("process-fail");
    let error = run_git(&folder, &["rev-parse", "--verify", "HEAD"], QUICK_TIMEOUT)
        .expect_err("no commits");
    assert!(!error.is_empty());
}

#[test]
fn a_command_that_runs_too_long_is_stopped() {
    let folder = temp_folder("process-timeout");
    let error = run_git(&folder, &["--version"], Duration::ZERO).expect_err("timed out");
    assert_eq!(error, "Git took too long to respond.");
}
