#![cfg(windows)]
use dawsha_winsafe::{liveness, Liveness};

#[test]
fn this_process_is_alive() {
    assert_eq!(liveness(std::process::id()), Liveness::Alive);
}

#[test]
fn an_exited_child_is_dead() {
    let mut child = std::process::Command::new("cmd")
        .args(["/c", "exit"])
        .spawn()
        .unwrap();
    let pid = child.id();
    child.wait().unwrap();
    drop(child);
    assert_eq!(liveness(pid), Liveness::Dead);
}

#[test]
fn pid_zero_is_dead() {
    assert_eq!(liveness(0), Liveness::Dead);
}

#[test]
fn reduced_motion_reads_without_failing() {
    // The value depends on this PC's settings; the call must just work.
    let _ = dawsha_winsafe::reduced_motion();
}
