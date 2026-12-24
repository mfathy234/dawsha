//! Pip's mood and motion: the mood the sessions give, the hop, the frame cap and reduced motion.

use dawsha_desktop::companion::{Companion, Mood};
use std::time::Instant;

#[test]
fn waiting_sessions_make_pip_wait_and_working_ones_work() {
    let now = Instant::now();
    let mut pip = Companion::new(now);
    pip.observe(1, 2, now);
    assert_eq!(pip.mood(now), Mood::Waiting);
    pip.observe(0, 2, now);
    assert_eq!(pip.mood(now), Mood::Working);
    pip.observe(0, 0, now);
    assert_eq!(pip.mood(now), Mood::Idle);
}
