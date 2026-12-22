//! Done notices only follow a turn that the window observed working and then settled.

use dawsha_core::ids::SessionId;
use dawsha_desktop::notify::DoneWatch;

#[test]
fn done_watch_ignores_its_baseline_and_waits_for_two_idle_scans() {
    let mut watch = DoneWatch::default();
    let session = SessionId(78);

    assert!(!watch.observe(session, false, false));
    assert!(!watch.observe(session, true, false));
    assert!(!watch.observe(session, false, false));
    assert!(watch.observe(session, false, false));
    assert!(!watch.observe(session, false, false));
}

#[test]
fn a_new_working_turn_rearms_the_done_notice() {
    let mut watch = DoneWatch::default();
    let session = SessionId(79);
    watch.observe(session, true, false);
    watch.observe(session, false, false);
    assert!(watch.observe(session, false, false));
    watch.observe(session, true, false);
    watch.observe(session, false, false);
    assert!(watch.observe(session, false, false));
}

#[test]
fn blocked_turns_wait_for_work_to_resume_before_done() {
    let mut watch = DoneWatch::default();
    let session = SessionId(80);
    watch.observe(session, true, false);
    assert!(!watch.observe(session, false, true));
    assert!(!watch.observe(session, false, false));
    assert!(!watch.observe(session, false, false));
    watch.observe(session, true, false);
    watch.observe(session, false, false);
    assert!(watch.observe(session, false, false));
}
