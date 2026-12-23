//! A folder printed by a program is looked at away from the supervisor's loop, and a network or
//! device path is never looked at. The checker is injected, so no test here can contact a host.

use dawsha_core::ids::SessionId;
use dawsha_supervisor::folder_checks::FolderChecks;
use dawsha_terminal::osc::{OscEvent, OscParser};
use std::sync::mpsc::{self, Receiver};
use std::sync::{Arc, Mutex};
use std::time::{Duration, Instant};

const SLOW: &str = r"C:\slow";

/// Checks that note every folder they were given; the slow one waits until the test lets it go.
fn checks(seen: &Arc<Mutex<Vec<String>>>, release: Receiver<()>) -> FolderChecks {
    let seen = seen.clone();
    let release = Mutex::new(release);
    FolderChecks::new(Arc::new(move |folder: &str| {
        if let Ok(mut seen) = seen.lock() {
            seen.push(folder.to_string());
        }
        if folder == SLOW {
            if let Ok(release) = release.lock() {
                let _ = release.recv_timeout(Duration::from_secs(30));
            }
        }
        Some(folder.to_string())
    }))
}

fn wait_for(checks: &mut FolderChecks, wanted: usize) -> Vec<(SessionId, String)> {
    let end = Instant::now() + Duration::from_secs(10);
    let mut found = Vec::new();
    while found.len() < wanted && Instant::now() < end {
        found.extend(checks.answers());
        std::thread::sleep(Duration::from_millis(5));
    }
    found
}

#[test]
fn a_network_or_device_path_printed_by_a_program_is_never_checked() {
    let seen = Arc::new(Mutex::new(Vec::new()));
    let (_release, wait) = mpsc::channel();
    let mut checks = checks(&seen, wait);
    for uri in [
        "%5C%5Chost%5Cshare",
        "/%5C%5Chost%5Cshare",
        "%2F%2Fhost/share",
        "localhost/%2F%3F%3F/UNC/host/share",
        r"/\host/share",
        "%5C%5C%3F%5CUNC%5Chost%5Cshare",
        "%5C%5C.%5Cpipe%5Cx",
    ] {
        let printed = format!("\x1b]7;file://{uri}\x07");
        for event in OscParser::default().feed(printed.as_bytes()) {
            if let OscEvent::Directory(folder) = event {
                checks.request(SessionId(1), folder);
            }
        }
    }
    for path in [r"\\host\share", "//host/share", r"\/host\share", r"\??\x"] {
        checks.request(SessionId(1), path.into());
        assert_eq!(dawsha_supervisor::paths::existing_folder(path), None);
    }
    std::thread::sleep(Duration::from_millis(100));
    assert!(checks.answers().is_empty());
    assert!(seen.lock().expect("no check panicked").is_empty());
}

#[test]
fn a_hanging_check_delays_no_other_session_and_the_newest_report_wins() {
    let seen = Arc::new(Mutex::new(Vec::new()));
    let (release, wait) = mpsc::channel();
    let mut checks = checks(&seen, wait);
    checks.request(SessionId(1), SLOW.into());
    checks.request(SessionId(1), r"C:\older".into());
    checks.request(SessionId(1), r"C:\newest".into());
    checks.request(SessionId(2), r"C:\other".into());
    assert_eq!(
        wait_for(&mut checks, 1),
        [(SessionId(2), r"C:\other".to_string())]
    );
    release.send(()).expect("the slow check waits");
    assert_eq!(
        wait_for(&mut checks, 2),
        [
            (SessionId(1), SLOW.to_string()),
            (SessionId(1), r"C:\newest".to_string()),
        ]
    );
}
