//! The real process listing, checked only against this test's own process and a child it starts itself.

#![cfg(windows)]

use std::process::{Command, Stdio};

#[test]
fn the_listing_contains_this_process_and_the_child_it_started_with_the_right_parent() {
    let own = std::process::id();
    let mut child = Command::new("cmd.exe")
        .args(["/d", "/c", "set /p wait="])
        .stdin(Stdio::piped())
        .stdout(Stdio::null())
        .spawn()
        .expect("start a harmless child");
    let rows = dawsha_winsafe::process_tree::process_snapshot().expect("list processes");
    drop(child.stdin.take());
    child.wait().expect("the child ends once its input closes");

    let me = rows.iter().find(|row| row.pid == own).expect("own process");
    let started = rows
        .iter()
        .find(|row| row.pid == child.id())
        .expect("child process");
    assert_eq!(started.parent_pid, own);
    assert!(started.image.eq_ignore_ascii_case("cmd.exe"));
    assert!(me.created.expect("own start") <= started.created.expect("child start"));

    // The token check and the reads of another process's memory, run on this process only.
    assert_eq!(
        dawsha_winsafe::is_current_user_agent_worker(own, true),
        Some(false)
    );
    let read = dawsha_winsafe::agent_process_environment(own).expect("read own process");
    let folder = std::env::current_dir().expect("own folder");
    assert_eq!(
        read.current_directory.trim_end_matches('\\'),
        folder.to_string_lossy().trim_end_matches('\\')
    );
}
