//! Process-tree reads and creation-time identity for the processes this test starts itself (ping and cmd only).

#![cfg(windows)]

use std::process::{Command, Stdio};
use std::thread;
use std::time::{Duration, Instant};

use dawsha_winsafe::{is_running, process_tree, TreeProcess};

fn spawn(args: &[&str]) -> std::process::Child {
    Command::new("cmd")
        .args(args)
        .stdin(Stdio::null())
        .stdout(Stdio::null())
        .stderr(Stdio::null())
        .spawn()
        .expect("start cmd")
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

fn stop_tree(pid: u32) {
    let _ = Command::new("taskkill")
        .args(["/PID", &pid.to_string(), "/T", "/F"])
        .stdout(Stdio::null())
        .stderr(Stdio::null())
        .status();
}

#[test]
fn tree_lists_the_root_and_its_grandchild() {
    let mut root = spawn(&["/c", "cmd /c ping -n 30 127.0.0.1 >nul"]);
    let pid = root.id();
    let grew = wait_until(Duration::from_secs(10), || process_tree(pid).len() >= 3);
    let tree = process_tree(pid);
    stop_tree(pid);
    let _ = root.wait();
    assert!(grew, "expected cmd, cmd and ping in the tree, got {tree:?}");
    assert_eq!(tree[0].pid, pid);
    assert!(tree.iter().all(|process| process.pid != 0));
}

#[test]
fn is_running_follows_pid_and_creation_time() {
    let mut root = spawn(&["/c", "ping -n 30 127.0.0.1 >nul"]);
    let pid = root.id();
    let started = wait_until(Duration::from_secs(10), || !process_tree(pid).is_empty());
    assert!(started);
    let real = process_tree(pid)[0];
    let wrong_time = TreeProcess {
        pid,
        created: real.created.wrapping_add(1),
    };
    assert!(is_running(&real));
    assert!(!is_running(&wrong_time));
    stop_tree(pid);
    let _ = root.wait();
    assert!(!is_running(&real));
}

#[test]
fn unknown_root_has_an_empty_tree() {
    assert!(process_tree(0).is_empty());
}
