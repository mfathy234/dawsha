//! Presence readers return idle, lock and sleep facts through a small testable boundary.

use dawsha_winsafe::presence::PresenceSource;

#[cfg(windows)]
#[test]
fn windows_presence_calls_return_a_sane_idle_sample() {
    let facts = dawsha_winsafe::presence::SystemPresenceSource::default()
        .read()
        .expect("read harmless local Windows presence");
    assert!(facts.idle_seconds < u64::from(u32::MAX));
}
