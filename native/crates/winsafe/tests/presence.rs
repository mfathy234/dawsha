//! Presence readers return idle, lock and sleep facts through a small testable boundary.

use dawsha_winsafe::presence::{PresenceFacts, PresenceSource};

struct Fixed(PresenceFacts);

impl PresenceSource for Fixed {
    fn read(&mut self) -> Result<PresenceFacts, String> {
        Ok(self.0)
    }
}

#[test]
fn fake_presence_source_returns_all_facts() {
    let facts = PresenceFacts {
        idle_seconds: 321,
        locked: true,
        suspended: false,
    };
    assert_eq!(Fixed(facts).read().expect("fake facts"), facts);
}

#[cfg(windows)]
#[test]
fn windows_presence_calls_return_a_sane_idle_sample() {
    let facts = dawsha_winsafe::presence::SystemPresenceSource::default()
        .read()
        .expect("read harmless local Windows presence");
    assert!(facts.idle_seconds < u64::from(u32::MAX));
}
