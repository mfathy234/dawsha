use dawsha_desktop::home::CardState;
use dawsha_desktop::home_day::{day_sessions, day_start, PaneDay, RecapDay};
use dawsha_desktop::pane::Kind;

const HOUR: i64 = 3_600_000;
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
fn a_live_pane_shows_once_even_when_the_report_lists_its_session() {
    let start = day_start(NOW);
    let recap = [finished("s1", start + HOUR, start + 2 * HOUR)];
    let panes = [live(3, Some("s1"), CardState::Working)];
    let sessions = day_sessions(&panes, &recap, NOW, start);
    assert_eq!(sessions.len(), 1);
    assert_eq!(sessions[0].pane, Some(3));
    assert_eq!(sessions[0].start, start + HOUR);
}
