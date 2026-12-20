//! When the supervisor dies, Windows ends every program it started (they share a kill-on-close job),
//! so agents never linger without a window that can reach them.
mod common;
use common::{pump_until, spawn, Screens, Supervisor};
use std::process::Command;
use std::time::{Duration, Instant};

fn running(marker: &str) -> bool {
    let script = format!(
        "@(Get-CimInstance Win32_Process | Where-Object {{ $_.CommandLine -like '*{marker}*' -and $_.Name -eq 'powershell.exe' -and $_.ProcessId -ne $PID }}).Count"
    );
    let out = Command::new("powershell")
        .args(["-NoProfile", "-Command", &script])
        .output()
        .expect("query processes");
    String::from_utf8_lossy(&out.stdout)
        .trim()
        .parse::<u32>()
        .unwrap_or(0)
        > 0
}

#[test]
fn programs_end_when_the_supervisor_is_killed() {
    let marker = format!("dawsha-job-test-{}", std::process::id());
    let mut sup = Supervisor::start();
    let mut client = sup.connect();
    let mut screens = Screens::default();
    let command = format!("Write-Output started; Start-Sleep 120 # {marker}");
    spawn(
        &mut client,
        &["powershell.exe", "-NoProfile", "-Command", &command],
    );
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
