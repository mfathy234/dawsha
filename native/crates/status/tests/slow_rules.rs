//! A rule is switched off only after it runs over its time budget several times in a row, so one
//! slow run on a busy machine does not stop detection for the rest of the session.

use dawsha_status::rules::SlowRules;

#[test]
fn one_slow_run_keeps_the_rule_on() {
    let mut slow = SlowRules::default();
    assert!(!slow.record("claude.proceed", true));
    assert!(!slow.is_off("claude.proceed"));
}

#[test]
fn three_slow_runs_in_a_row_switch_the_rule_off() {
    let mut slow = SlowRules::default();
    assert!(!slow.record("claude.proceed", true));
    assert!(!slow.record("claude.proceed", true));
    assert!(slow.record("claude.proceed", true));
    assert!(slow.is_off("claude.proceed"));
}

#[test]
fn a_fast_run_clears_the_count() {
    let mut slow = SlowRules::default();
    slow.record("claude.proceed", true);
    slow.record("claude.proceed", true);
    slow.record("claude.proceed", false);
    assert!(!slow.record("claude.proceed", true));
    assert!(!slow.is_off("claude.proceed"));
}

#[test]
fn rules_are_counted_apart() {
    let mut slow = SlowRules::default();
    slow.record("claude.proceed", true);
    slow.record("claude.proceed", true);
    assert!(!slow.record("codex.approve", true));
    assert!(!slow.is_off("codex.approve"));
}
