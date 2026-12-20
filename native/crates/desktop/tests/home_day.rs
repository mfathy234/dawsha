use dawsha_desktop::home::CardState;
use dawsha_desktop::home_day::{
    axis_labels, bar_fact, clock_text, day_axis, day_footer, day_sessions, day_start, footer_words,
    layout_lanes, DaySession, PaneDay, RecapDay, MAX_LANES,
};
use dawsha_desktop::pane::Kind;

const HOUR: i64 = 3_600_000;
const MINUTE: i64 = 60_000;
const NOW: i64 = 1_780_000_000_000;

fn finished(id: &str, started: i64, ended: i64) -> RecapDay {
    RecapDay {
        id: id.to_string(),
        kind: Kind::Claude,
        title: format!("Session {id}"),
        started,
        ended,
    }
}

fn live(pane: usize, session_id: Option<&str>, state: CardState) -> PaneDay {
    PaneDay {
        pane,
        kind: Kind::Codex,
        title: format!("Pane {pane}"),
        state,
        session_id: session_id.map(str::to_string),
        started: None,
    }
}

#[test]
fn a_session_that_ended_before_today_is_left_off_the_day() {
    let start = day_start(NOW);
    let sessions = day_sessions(
        &[],
        &[finished("old", start - 2 * HOUR, start - HOUR)],
        NOW,
        start,
    );
    assert!(sessions.is_empty());
}

#[test]
fn a_finished_session_runs_at_least_five_minutes_and_has_no_pane() {
    let start = day_start(NOW);
    let sessions = day_sessions(
        &[],
        &[finished("done", start + HOUR, start + HOUR + MINUTE)],
        NOW,
        start,
    );
    assert_eq!(sessions.len(), 1);
    assert_eq!(sessions[0].state, CardState::Done);
    assert_eq!(sessions[0].pane, None);
    assert_eq!(sessions[0].end - sessions[0].start, 5 * MINUTE);
}

#[test]
fn a_live_pane_shows_once_even_when_the_report_lists_its_session() {
    let start = day_start(NOW);
    let recap = [finished("s1", start + HOUR, start + 2 * HOUR)];
    let panes = [live(3, Some("s1"), CardState::Working)];
    let sessions = day_sessions(&panes, &recap, NOW, start);
    assert_eq!(sessions.len(), 1);
    assert_eq!(sessions[0].pane, Some(3));
    assert_eq!(sessions[0].start, start + HOUR);
}

#[test]
fn a_live_pane_with_no_known_start_begins_now() {
    let start = day_start(NOW);
    let sessions = day_sessions(&[live(0, None, CardState::Needs)], &[], NOW, start);
    assert_eq!(sessions[0].start, NOW);
    assert_eq!(sessions[0].end, NOW + 5 * MINUTE);
}

fn bar(start: i64, end: i64, state: CardState) -> DaySession {
    DaySession {
        pane: None,
        kind: Kind::Claude,
        title: "Work".to_string(),
        state,
        start,
        end,
    }
}

#[test]
fn sessions_that_overlap_take_separate_lanes_and_later_ones_reuse_a_lane() {
    let start = day_start(NOW);
    let sessions = vec![
        bar(start + HOUR, start + 3 * HOUR, CardState::Done),
        bar(start + 2 * HOUR, start + 4 * HOUR, CardState::Done),
        bar(start + 7 * HOUR, start + 8 * HOUR, CardState::Done),
    ];
    let axis = day_axis(&sessions, NOW, start);
    let layout = layout_lanes(&sessions, axis, start);
    assert_eq!(layout.lanes.len(), 2);
    assert_eq!(layout.lanes[0].bars.len(), 2);
    assert_eq!(layout.lanes[1].bars.len(), 1);
    assert_eq!(layout.hidden, 0);
}

#[test]
fn sessions_past_the_lane_limit_are_counted_as_hidden() {
    let start = day_start(NOW);
    let sessions: Vec<DaySession> = (0..MAX_LANES + 2)
        .map(|_| bar(start + HOUR, start + 3 * HOUR, CardState::Working))
        .collect();
    let axis = day_axis(&sessions, NOW, start);
    let layout = layout_lanes(&sessions, axis, start);
    assert_eq!(layout.lanes.len(), MAX_LANES);
    assert_eq!(layout.hidden, 2);
}

#[test]
fn an_empty_day_still_has_one_lane_to_draw() {
    let start = day_start(NOW);
    let axis = day_axis(&[], NOW, start);
    assert!(axis.to - axis.from >= 6.0);
    let layout = layout_lanes(&[], axis, start);
    assert_eq!(layout.lanes.len(), 1);
    assert!(layout.lanes[0].bars.is_empty());
}

#[test]
fn the_footer_counts_active_time_and_waiting_sessions() {
    let start = day_start(NOW);
    let sessions = vec![
        bar(NOW - 42 * MINUTE, NOW, CardState::Needs),
        bar(start + HOUR, start + 2 * HOUR, CardState::Done),
    ];
    let footer = day_footer(&sessions, NOW);
    assert_eq!(footer.sessions, 2);
    assert_eq!(footer.waiting, 1);
    let words = footer_words(&footer);
    assert_eq!(words[0], "2 sessions");
    assert_eq!(words[1], "1h 42m active");
    assert_eq!(words[2], "1 waiting");
}

#[test]
fn a_bar_reads_its_state_and_span_or_waiting() {
    assert_eq!(
        bar_fact(&bar(NOW - 42 * MINUTE, NOW, CardState::Working), NOW),
        "working · 42m"
    );
    assert_eq!(
        bar_fact(&bar(NOW - MINUTE, NOW, CardState::Needs), NOW),
        "needs you"
    );
}

#[test]
fn the_axis_carries_exactly_one_now_label_in_order() {
    let start = day_start(NOW);
    let sessions = vec![bar(start + HOUR, start + 3 * HOUR, CardState::Done)];
    let axis = day_axis(&sessions, NOW, start);
    let labels = axis_labels(axis, NOW, start);
    assert_eq!(labels.iter().filter(|label| label.now).count(), 1);
    assert!(labels
        .windows(2)
        .all(|pair| pair[0].percent <= pair[1].percent));
    let now_label = labels
        .iter()
        .find(|label| label.now)
        .map(|label| label.text.clone());
    assert_eq!(now_label, Some(clock_text(NOW)));
}

#[test]
fn the_day_starts_at_local_midnight_before_now() {
    let start = day_start(NOW);
    assert!(start <= NOW);
    assert!(NOW - start < 24 * HOUR);
}
