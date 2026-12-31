//! When the supervisor dies, Windows ends every program it started (they share a kill-on-close job),
//! so agents never linger without a window that can reach them.
//! On macOS the closing terminal hangs up on them instead, which ends all but those that ignore a hang-up or left
//! the terminal.
use crate::common::{pump_until, running, spawn, Screens, Supervisor};
use std::time::{Duration, Instant};

#[test]
fn programs_end_when_the_supervisor_is_killed() {
    let marker = format!("dawsha-job-test-{}", std::process::id());
    let mut sup = Supervisor::start();
    let mut client = sup.connect();
    let mut screens = Screens::default();
    if cfg!(windows) {
        let command = format!("Write-Output started; Start-Sleep 120 # {marker}");
        spawn(
            &mut client,
            &["powershell.exe", "-NoProfile", "-Command", &command],
        );
    } else {
        // The inner shell stands for what a program starts itself.
        let command = format!("echo started; sh -c 'sleep 120; : {marker}'; : {marker}");
        spawn(&mut client, &["/bin/sh", "-c", &command]);
    }
    assert!(
        pump_until(&mut client, &mut screens, 30, |s| s
            .1
            .first()
            .is_some_and(|id| s.text(*id).contains("started"))),
        "program started"
    );
    assert!(running(&marker), "program is running under the supervisor");

    sup.child.kill().expect("kill supervisor");
    let _ = sup.child.wait();
    let end = Instant::now() + Duration::from_secs(10);
    while running(&marker) {
        assert!(Instant::now() < end, "program outlived the supervisor");
        std::thread::sleep(Duration::from_millis(200));
    }
}
