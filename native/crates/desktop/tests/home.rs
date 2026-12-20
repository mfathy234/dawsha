use dawsha_desktop::home::{
    bar_heights, card_state, changes_text, group_cards, span_text, CardState, RefreshGate,
    SessionCard, REFRESH_EVERY,
};
use dawsha_status::rules::RuleState;
use std::time::{Duration, Instant};

fn card(pane: usize, title: &str, state: CardState) -> SessionCard {
    SessionCard {
        pane,
        title: title.to_string(),
        agent: "Claude Code",
        state,
    }
}

#[test]
fn an_ended_session_is_done_whatever_its_screen_says() {
    assert_eq!(card_state(Some(RuleState::Blocked), true), CardState::Done);
    assert_eq!(card_state(None, true), CardState::Done);
}

#[test]
fn a_live_session_follows_its_screen() {
    assert_eq!(
        card_state(Some(RuleState::Blocked), false),
        CardState::Needs
    );
    assert_eq!(
        card_state(Some(RuleState::Working), false),
        CardState::Working
    );
    assert_eq!(card_state(Some(RuleState::Idle), false), CardState::Idle);
    assert_eq!(card_state(None, false), CardState::Idle);
}

#[test]
fn cards_are_grouped_and_each_group_keeps_its_order() {
    let groups = group_cards(vec![
        card(0, "first idle", CardState::Idle),
        card(1, "waiting", CardState::Needs),
        card(2, "busy", CardState::Working),
        card(3, "second idle", CardState::Idle),
        card(4, "finished", CardState::Done),
        card(5, "also waiting", CardState::Needs),
    ]);
    let titles = |state| {
        groups
            .group(state)
            .iter()
            .map(|c| c.title.as_str())
            .collect::<Vec<_>>()
    };
    assert_eq!(titles(CardState::Needs), ["waiting", "also waiting"]);
    assert_eq!(titles(CardState::Working), ["busy"]);
    assert_eq!(titles(CardState::Idle), ["first idle", "second idle"]);
    assert_eq!(titles(CardState::Done), ["finished"]);
    assert_eq!(groups.len(), 6);
    assert!(!groups.is_empty());
}

#[test]
fn no_cards_make_empty_groups() {
    let groups = group_cards(Vec::new());
    assert!(groups.is_empty());
    assert_eq!(groups.len(), 0);
    assert!(groups.group(CardState::Needs).is_empty());
}

#[test]
fn group_headings_read_as_home_words_them() {
    assert_eq!(CardState::Needs.label(), "Needs you");
    assert_eq!(CardState::Working.label(), "Working");
    assert_eq!(CardState::Idle.label(), "Idle");
    assert_eq!(CardState::Done.label(), "Done");
}

#[test]
fn spans_read_as_minutes_then_hours() {
    assert_eq!(span_text(0), "0m");
    assert_eq!(span_text(-5_000), "0m");
    assert_eq!(span_text(29_000), "0m");
    assert_eq!(span_text(30_000), "1m");
    assert_eq!(span_text(42 * 60_000), "42m");
    assert_eq!(span_text(59 * 60_000 + 40_000), "1h 00m");
    assert_eq!(span_text(125 * 60_000), "2h 05m");
}

#[test]
fn recap_changes_read_with_plural_files() {
    assert_eq!(changes_text(0, 0, 0), "No changes");
    assert_eq!(changes_text(0, 9, 9), "No changes");
    assert_eq!(changes_text(1, 3, 1), "+3 −1 · 1 file");
    assert_eq!(changes_text(4, 120, 0), "+120 −0 · 4 files");
}

#[test]
fn bars_scale_to_the_largest_value() {
    assert_eq!(
        bar_heights(&[1.0, 2.0, 4.0], 100.0),
        vec![25.0, 50.0, 100.0]
    );
}

#[test]
fn an_empty_or_all_zero_series_draws_no_bars() {
    assert!(bar_heights(&[], 96.0).is_empty());
    assert_eq!(bar_heights(&[0.0, 0.0], 96.0), vec![0.0, 0.0]);
}

#[test]
fn values_that_are_not_finite_or_positive_draw_nothing_and_do_not_scale_the_rest() {
    assert_eq!(
        bar_heights(&[f64::NAN, 2.0, -1.0, f64::INFINITY, 1.0], 50.0),
        vec![0.0, 50.0, 0.0, 0.0, 25.0]
    );
}

#[test]
fn home_reloads_first_then_at_most_every_five_seconds() {
    let start = Instant::now();
    let mut gate = RefreshGate::default();
    assert!(gate.due(start));
    gate.mark(start);
    assert!(!gate.due(start));
    assert!(!gate.due(start + REFRESH_EVERY - Duration::from_millis(1)));
    assert!(gate.due(start + REFRESH_EVERY));
    assert!(gate.due(start + Duration::from_secs(60)));
}

#[test]
fn a_clock_that_runs_backwards_does_not_trigger_a_reload() {
    let start = Instant::now();
    let mut gate = RefreshGate::default();
    gate.mark(start + Duration::from_secs(10));
    assert!(!gate.due(start));
}
