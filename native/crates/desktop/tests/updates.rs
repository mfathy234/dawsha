use dawsha_desktop::updates::*;

fn state(status: UpdateStatus) -> UpdateState {
    let mut s = UpdateState::new("1.16.5", UpdateMode::Installed);
    s.status = status;
    s.version = Some("1.17.0".into());
    s
}

#[test]
fn new_state_is_idle() {
    let s = UpdateState::new("1.0.0", UpdateMode::Dev);
    assert_eq!(
        (s.status, s.version, s.checked_at, s.dismissed),
        (UpdateStatus::Idle, None, None, false)
    );
}

#[test]
fn modes_are_detected_in_order() {
    assert_eq!(
        detect_mode(true, Some("D:\\Apps"), false),
        UpdateMode::Portable
    );
    assert_eq!(detect_mode(true, Some(""), false), UpdateMode::Installed);
    assert_eq!(detect_mode(false, None, false), UpdateMode::Dev);
    assert_eq!(detect_mode(false, None, true), UpdateMode::Installed);
}

#[test]
fn the_pill_shows_when_there_is_something_to_do() {
    assert!(!show_pill(&UpdateState {
        mode: UpdateMode::Dev,
        ..state(UpdateStatus::Error)
    }));
    assert!(show_pill(&state(UpdateStatus::Downloading)));
    assert!(show_pill(&state(UpdateStatus::Available)));
    assert!(!show_pill(&UpdateState {
        dismissed: true,
        ..state(UpdateStatus::Ready)
    }));
    assert!(!show_pill(&UpdateState {
        dismissed: true,
        ..state(UpdateStatus::Error)
    }));
    assert!(!show_pill(&state(UpdateStatus::Idle)));
}

#[test]
fn pill_labels() {
    assert_eq!(
        pill_label(&UpdateState {
            percent: 41.6,
            ..state(UpdateStatus::Downloading)
        }),
        "Downloading 1.17.0 42%"
    );
    assert_eq!(pill_label(&state(UpdateStatus::Ready)), "Restart to update");
    assert_eq!(pill_label(&state(UpdateStatus::Error)), "Update failed");
    assert_eq!(pill_label(&state(UpdateStatus::Available)), "Update 1.17.0");
    assert_eq!(
        pill_label(&UpdateState {
            version: None,
            ..state(UpdateStatus::Available)
        }),
        "Update "
    );
}

#[test]
fn ago_reads_naturally() {
    let min = 60_000;
    assert_eq!(format_ago(1000, 1000 + 59_999), "just now");
    assert_eq!(format_ago(0, min), "1 minute ago");
    assert_eq!(format_ago(0, 59 * min), "59 minutes ago");
    assert_eq!(format_ago(0, 60 * min), "1 hour ago");
    assert_eq!(format_ago(0, 23 * 60 * min), "23 hours ago");
    assert_eq!(format_ago(0, 24 * 60 * min), "1 day ago");
    assert_eq!(format_ago(0, 72 * 60 * min), "3 days ago");
    assert_eq!(
        format_ago(5000, 1000),
        "just now",
        "a clock going back is not negative"
    );
}

#[test]
fn status_lines() {
    let dev = UpdateState::new("1.16.5", UpdateMode::Dev);
    assert_eq!(
        status_line(&dev, 0),
        "Dawsha 1.16.5 · development build: updates are off"
    );
    let portable = UpdateState::new("1.16.5", UpdateMode::Portable);
    assert_eq!(
        status_line(&portable, 0),
        "Dawsha 1.16.5 · portable build: updates from GitHub"
    );
    assert_eq!(
        status_line(&state(UpdateStatus::Checking), 0),
        "Dawsha 1.16.5 · checking for updates…"
    );
    assert_eq!(
        status_line(&state(UpdateStatus::Downloading), 0),
        "Dawsha 1.16.5 · downloading 1.17.0"
    );
    assert_eq!(
        status_line(&state(UpdateStatus::Ready), 0),
        "Dawsha 1.16.5 · update ready, restart to install"
    );
    assert_eq!(
        status_line(&state(UpdateStatus::Idle), 0),
        "Dawsha 1.16.5 · not checked yet"
    );
    let checked = UpdateState {
        checked_at: Some(0),
        ..state(UpdateStatus::Idle)
    };
    assert_eq!(
        status_line(&checked, 2 * 3_600_000),
        "Dawsha 1.16.5 · up to date · checked 2 hours ago"
    );
}

#[test]
fn errors_read_plainly() {
    assert_eq!(
        friendly_error(None),
        ("The update could not be completed.".to_string(), None)
    );
    assert_eq!(
        friendly_error(Some("   ")),
        ("The update could not be completed.".to_string(), None)
    );
    let (msg, detail) = friendly_error(Some("net::ERR_CONNECTION_TIMED_OUT\n    at stack"));
    assert_eq!(
        msg,
        "Couldn't reach GitHub. Check your connection and try again."
    );
    assert_eq!(detail.as_deref(), Some("net::ERR_CONNECTION_TIMED_OUT"));
    assert_eq!(
        friendly_error(Some("Disk full\nmore")),
        ("Disk full".to_string(), None)
    );
    let long = "ع".repeat(300);
    assert_eq!(friendly_error(Some(&long)).0.chars().count(), 160);
}
