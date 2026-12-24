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
