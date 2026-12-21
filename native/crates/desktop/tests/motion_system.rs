//! Reduced motion from the system setting, and the loading spinner's turn.

use dawsha_desktop::ui::motion::system_reduced_motion;
use dawsha_desktop::ui::spinner::{spinner_angle, TURN};
use std::f32::consts::TAU;
use std::time::Duration;

#[test]
fn system_reduced_motion_reads_without_panicking() {
    let _ = system_reduced_motion();
}

#[test]
fn reduced_motion_keeps_the_spinner_still() {
    for millis in [0, 225, 450, 900, 1_700] {
        assert_eq!(spinner_angle(Duration::from_millis(millis), true), 0.0);
    }
}

#[test]
fn the_spinner_turns_and_advances_with_time() {
    assert_eq!(spinner_angle(Duration::ZERO, false), 0.0);
    let quarter = spinner_angle(TURN / 4, false);
    let half = spinner_angle(TURN / 2, false);
    assert!((quarter - TAU / 4.0).abs() < 1e-4);
    assert!(half > quarter);
}

#[test]
fn the_spinner_wraps_at_a_full_turn() {
    let wrapped = spinner_angle(TURN, false);
    assert!(wrapped.abs() < 1e-4 || (TAU - wrapped).abs() < 1e-4);
    let next_turn = spinner_angle(TURN + TURN / 4, false);
    assert!((next_turn - TAU / 4.0).abs() < 1e-3);
}
