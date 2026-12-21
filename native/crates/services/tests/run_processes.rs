//! Dedicated run processes: capture, duplicates, tree stop, bounded output and shutdown (runProcesses.test.ts, runProcessIntegration.test.ts).

#![cfg(windows)]

mod common;

use std::path::Path;
use std::process::{Command, Stdio};
use std::sync::Arc;
use std::thread;
use std::time::{Duration, Instant};

use common::TempTree;
use dawsha_services::run_commands::{RunCommand, RunTarget};
use dawsha_services::run_launch::kill_run_tree;
use dawsha_services::run_processes::{
    Changed, RunProcesses, RunSnapshot, RunStatus, MAX_OUTPUT_CHARS,
};
use dawsha_winsafe::{is_running, process_tree};

fn registry() -> RunProcesses {
    let changed: Changed = Arc::new(|_runs: Vec<RunSnapshot>| {});
    RunProcesses::new(changed)
}

fn shell(id: &str, line: &str) -> RunCommand {
    RunCommand {
        framework: None,
        id: id.into(),
        name: id.into(),
        cwd: ".".into(),
        source: "Local override".into(),
        display: line.into(),
        executable: None,
        args: None,
        shell_command: Some(line.into()),
    }
}

fn program(id: &str, executable: &str, args: &[&str]) -> RunCommand {
    RunCommand {
        framework: None,
        id: id.into(),
        name: id.into(),
        cwd: ".".into(),
        source: "Local override".into(),
        display: executable.into(),
        executable: Some(executable.into()),
        args: Some(args.iter().map(|a| a.to_string()).collect()),
        shell_command: None,
    }
}

fn target_for(folder: &Path) -> RunTarget {
    RunTarget {
        project_id: "project".into(),
        folder: folder.to_string_lossy().into_owned(),
    }
}

fn wait_until(timeout: Duration, mut done: impl FnMut() -> bool) -> bool {
    let deadline = Instant::now() + timeout;
    while Instant::now() < deadline {
        if done() {
            return true;
        }
        thread::sleep(Duration::from_millis(50));
    }
    false
}

fn status_of(runs: &RunProcesses, id: &str) -> Option<RunSnapshot> {
    runs.list().into_iter().find(|run| run.id == id)
}

#[test]
fn captures_cwd_and_output_then_retains_a_failed_run() {
    let tree = TempTree::new("proc-capture");
    let runs = registry();
    let command = shell("capture", "echo first & echo port in use 1>&2 & exit /b 1");
    let started = runs
        .start(&target_for(tree.path()), &command, tree.path())
        .expect("start");
    assert!(Path::new(&started.cwd).is_dir());
    let finished = wait_until(Duration::from_secs(15), || {
        status_of(&runs, &started.id).is_some_and(|run| run.status == RunStatus::Failed)
    });
    assert!(finished, "run should finish as failed");
    let run = status_of(&runs, &started.id).expect("retained run");
    assert!(run.output.contains("first"));
    assert!(run.output.contains("port in use"));
    assert_eq!(run.exit_code, Some(1));
}

#[test]
fn rejects_a_duplicate_command_in_the_same_checkout_until_it_is_stopped() {
    let tree = TempTree::new("proc-duplicate");
    let runs = registry();
    let command = program("ping", "cmd", &["/c", "ping", "-n", "30", "127.0.0.1"]);
    let first = runs
        .start(&target_for(tree.path()), &command, tree.path())
        .expect("first start");
    let second = runs.start(&target_for(tree.path()), &command, tree.path());
    assert!(second.is_err_and(|e| e.message().contains("already running")));
    runs.stop(&first.id).expect("stop");
    assert!(wait_until(Duration::from_secs(15), || {
        status_of(&runs, &first.id).is_some_and(|run| run.status == RunStatus::Stopped)
    }));
    runs.dispose();
}

#[test]
fn stops_the_whole_process_tree_of_a_shell_command() {
    let tree = TempTree::new("proc-tree");
    let runs = registry();
    let command = shell("tree", "ping -n 30 127.0.0.1");
    let started = runs
        .start(&target_for(tree.path()), &command, tree.path())
        .expect("start");
    thread::sleep(Duration::from_millis(300));
    runs.stop(&started.id).expect("stop tree");
    assert!(wait_until(Duration::from_secs(15), || {
        status_of(&runs, &started.id).is_some_and(|run| run.status == RunStatus::Stopped)
    }));
}

#[test]
fn bounds_retained_output_and_reports_missing_executables_without_starting() {
    let tree = TempTree::new("proc-bounds");
    let runs = registry();
    let command = program(
        "bounds",
        "powershell",
        &["-NoProfile", "-Command", "Write-Output ('x' * 250000)"],
    );
    let started = runs
        .start(&target_for(tree.path()), &command, tree.path())
        .expect("start");
    assert!(wait_until(Duration::from_secs(30), || {
        status_of(&runs, &started.id).is_some_and(|run| run.status == RunStatus::Exited)
    }));
    let run = status_of(&runs, &started.id).expect("run");
    assert!(run.output.chars().count() <= MAX_OUTPUT_CHARS);
    assert!(run.output.contains('x'));

    let missing = program("missing", "dawsha-no-such-tool", &[]);
    let rejected = runs.start(&target_for(tree.path()), &missing, tree.path());
    assert!(rejected.is_err_and(|e| e.message().contains("is not installed")));
}

#[test]
fn dispose_stops_owned_runs_and_refuses_new_ones() {
    let tree = TempTree::new("proc-dispose");
    let runs = registry();
    let command = program("keep", "cmd", &["/c", "ping", "-n", "30", "127.0.0.1"]);
    let started = runs
        .start(&target_for(tree.path()), &command, tree.path())
        .expect("start");
    runs.dispose();
    let run = status_of(&runs, &started.id).expect("run kept after dispose");
    assert!(!run.status.is_active());
    let refused = runs.start(&target_for(tree.path()), &command, tree.path());
    assert!(refused.is_err_and(|e| e.message().contains("closed")));
}

#[test]
fn stop_on_an_unknown_run_is_a_no_op() {
    let runs = registry();
    assert!(runs.stop("no-such-run").is_ok());
}

#[test]
fn stopping_a_tree_whose_child_already_exited_succeeds() {
    let mut root = Command::new("cmd")
        .args([
            "/c",
            "ping -n 30 127.0.0.1 >nul & ping -n 30 127.0.0.1 >nul",
        ])
        .stdin(Stdio::null())
        .stdout(Stdio::null())
        .stderr(Stdio::null())
        .spawn()
        .expect("start cmd");
    let pid = root.id();
    assert!(wait_until(Duration::from_secs(15), || process_tree(pid)
        .len()
        >= 2));
    let first = process_tree(pid)[1];
    let _ = Command::new("taskkill")
        .args(["/PID", &first.pid.to_string(), "/F"])
        .stdout(Stdio::null())
        .stderr(Stdio::null())
        .status();
    assert!(wait_until(Duration::from_secs(15), || !is_running(&first)));
    let outcome = kill_run_tree(pid);
    let _ = root.wait();
    assert!(
        outcome.is_ok(),
        "stop failed: {:?}",
        outcome.err().map(|e| e.message().to_string())
    );
    assert!(process_tree(pid).iter().all(|process| !is_running(process)));
}
