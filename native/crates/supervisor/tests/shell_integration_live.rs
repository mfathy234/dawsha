//! Runs the integrated Windows PowerShell in a private test PTY and checks emitted command facts.

#![cfg(windows)]

use dawsha_core::ids::SessionId;
use dawsha_supervisor::session::{Session, SpawnSpec};
use dawsha_terminal::osc::OscEvent;
use std::time::{Duration, Instant};

fn powershell() -> Session {
    Session::spawn(
        SessionId(701),
        &SpawnSpec {
            program: "powershell.exe".into(),
            args: vec!["-NoProfile".into()],
            cwd: Some(std::env::temp_dir()),
            env: vec![],
            cols: 100,
            rows: 30,
        },
    )
    .expect("start test PowerShell")
}

fn completion(session: &mut Session, command: &str) -> OscEvent {
    session
        .write_input(format!("{command}\r").as_bytes())
        .expect("type harmless command");
    let end = Instant::now() + Duration::from_secs(20);
    while Instant::now() < end {
        session.pump();
        if let Some(event) = session.take_osc_events().into_iter().find(|event| {
            matches!(event, OscEvent::CommandFinished { command: value, .. } if value == command)
        }) {
            return event;
        }
        std::thread::sleep(Duration::from_millis(20));
    }
    panic!("PowerShell did not report the command completion")
}

#[test]
fn real_powershell_reports_successful_command_and_start_folder() {
    // PowerShell names the folder in full even when it was started by a short name.
    let folder = std::fs::canonicalize(std::env::temp_dir()).expect("temporary folder");
    let mut session = powershell();
    let event = completion(&mut session, "echo dawsha-live-ok");
    assert!(
        matches!(&event, OscEvent::CommandFinished { exit_code: 0, folder: value, command: reported, .. } if std::fs::canonicalize(value).is_ok_and(|at| at == folder) && reported == "echo dawsha-live-ok"),
        "unexpected event {event:?}, expected folder {}",
        folder.display()
    );
    session.kill();
}

#[test]
fn real_powershell_reports_a_failing_command() {
    let mut session = powershell();
    let event = completion(&mut session, "Write-Error dawsha-live-fail");
    assert!(matches!(event, OscEvent::CommandFinished { exit_code, .. } if exit_code != 0));
    session.kill();
}
