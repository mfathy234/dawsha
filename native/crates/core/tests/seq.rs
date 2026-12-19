use dawsha_core::seq::{Decision, SeqTracker};

#[test]
fn accepts_increasing_sequences_in_a_generation() {
    let mut t = SeqTracker::new(4);
    assert_eq!(t.accept(1, 1), Decision::Accept);
    assert_eq!(t.accept(1, 2), Decision::Accept);
    assert_eq!(t.accept(1, 5), Decision::Accept);
}

#[test]
fn repeated_sequence_is_a_duplicate() {
    let mut t = SeqTracker::new(4);
    t.accept(1, 1);
    t.accept(1, 2);
    assert_eq!(t.accept(1, 2), Decision::Duplicate);
    assert_eq!(t.accept(1, 1), Decision::Duplicate);
}

#[test]
fn out_of_order_inside_the_window_is_accepted_once() {
    let mut t = SeqTracker::new(4);
    t.accept(1, 5);
    assert_eq!(t.accept(1, 3), Decision::Accept);
    assert_eq!(t.accept(1, 3), Decision::Duplicate);
}

#[test]
fn older_than_the_window_is_a_duplicate() {
    let mut t = SeqTracker::new(4);
    t.accept(1, 10);
    assert_eq!(t.accept(1, 6), Decision::Duplicate);
    assert_eq!(t.accept(1, 7), Decision::Accept);
}

#[test]
fn older_generation_is_stale() {
    let mut t = SeqTracker::new(4);
    t.accept(2, 1);
    assert_eq!(t.accept(1, 99), Decision::Stale);
}

#[test]
fn newer_generation_resets_the_window() {
    let mut t = SeqTracker::new(4);
    t.accept(1, 50);
    assert_eq!(t.accept(2, 1), Decision::Accept);
    assert_eq!(t.generation(), 2);
    assert_eq!(t.accept(2, 1), Decision::Duplicate);
    assert_eq!(t.accept(1, 51), Decision::Stale);
}

#[test]
fn nothing_seen_reports_generation_zero() {
    assert_eq!(SeqTracker::new(8).generation(), 0);
}
