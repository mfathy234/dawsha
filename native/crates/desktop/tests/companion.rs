//! Pip's mood and motion: the mood the sessions give, the hop, the frame cap and reduced motion.

use dawsha_desktop::companion::{
    animates, Companion, Mood, FRAME_INTERVAL, MAX_STEP_SECS, SLEEP_AFTER,
};
use std::time::{Duration, Instant};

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

#[test]
fn nothing_running_for_four_minutes_puts_pip_to_sleep() {
    let start = Instant::now();
    let mut pip = Companion::new(start);
    pip.observe(0, 0, start);
    assert_eq!(
        pip.mood(start + SLEEP_AFTER - Duration::from_secs(1)),
        Mood::Idle
    );
    assert_eq!(pip.mood(start + SLEEP_AFTER), Mood::Sleeping);
    pip.observe(0, 1, start + SLEEP_AFTER);
    assert_eq!(pip.mood(start + SLEEP_AFTER), Mood::Working);
}

#[test]
fn a_session_starting_to_wait_makes_pip_hop_once() {
    let now = Instant::now();
    let mut pip = Companion::new(now);
    assert!(!pip.observe(0, 0, now));
    assert!(pip.observe(1, 0, now));
    assert!(
        !pip.observe(1, 0, now),
        "no hop while the count stays the same"
    );
    assert!(!pip.observe(0, 0, now), "a count going down does not hop");
}

#[test]
fn frames_are_capped_at_the_frame_rate() {
    let start = Instant::now();
    let mut pip = Companion::new(start);
    assert!(
        !pip.advance(start, true),
        "the first frame only starts the clock"
    );
    assert!(!pip.advance(start + Duration::from_millis(5), true));
    assert!(pip.advance(start + FRAME_INTERVAL, true));
}

#[test]
fn a_long_stall_moves_the_animation_by_one_clamped_step() {
    let start = Instant::now();
    let mut pip = Companion::new(start);
    pip.advance(start, true);
    pip.observe(1, 0, start);
    assert!(pip.advance(start + Duration::from_secs(10), true));
    let peak = pip.lift();
    assert!(
        peak <= 200.0 * MAX_STEP_SECS + 1e-3,
        "lift {peak} moved too far in one frame"
    );
}

#[test]
fn reduced_motion_keeps_pip_still() {
    let start = Instant::now();
    let mut pip = Companion::new(start);
    pip.observe(1, 0, start);
    assert!(!animates(true));
    assert!(!pip.advance(start + Duration::from_secs(1), false));
    assert_eq!(pip.breath(), 0.0);
    assert_eq!(pip.lift(), 0.0);
    assert!(animates(false));
}

#[test]
fn the_hop_comes_back_to_the_ground() {
    let start = Instant::now();
    let mut pip = Companion::new(start);
    pip.advance(start, true);
    pip.observe(1, 0, start);
    let mut now = start;
    for _ in 0..200 {
        now += FRAME_INTERVAL;
        pip.advance(now, true);
    }
    assert_eq!(pip.lift(), 0.0);
}
