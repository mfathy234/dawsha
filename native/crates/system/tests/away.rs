use dawsha_system::away::{
    catch_up_headline, catch_up_rows, catch_up_wanted, limit_sentence, step_away, AwayFacts,
    AwayMemory, CatchUpKind, CatchUpSession, CatchUpState, AWAY_MIN_MS,
};

fn here() -> AwayFacts {
    AwayFacts {
        window_focused: true,
        locked: false,
        suspended: false,
        idle_seconds: 0,
    }
}

fn session(pane_id: &str, state: CatchUpState) -> CatchUpSession {
    CatchUpSession {
        pane_id: pane_id.into(),
        name: pane_id.into(),
        state,
        unread: false,
        since: 0,
        line: format!("{pane_id} line"),
        worked: false,
        ci_failed: String::new(),
        changed: None,
    }
}

#[test]
fn away_starts_for_focus_lock_sleep_and_long_idle_and_ends_on_return() {
    let initial = AwayMemory::default();
    assert_eq!(
        step_away(
            initial,
            AwayFacts {
                window_focused: false,
                ..here()
            },
            1000
        )
        .change,
        Some(dawsha_system::away::AwayChange {
            away: true,
            since: 1000
        })
    );
    assert!(
        step_away(
            initial,
            AwayFacts {
                locked: true,
                ..here()
            },
            5
        )
        .change
        .unwrap()
        .away
    );
    assert!(
        step_away(
            initial,
            AwayFacts {
                suspended: true,
                ..here()
            },
            5
        )
        .change
        .unwrap()
        .away
    );
    assert_eq!(
        step_away(
            initial,
            AwayFacts {
                idle_seconds: 600,
                ..here()
            },
            1_000_000
        )
        .change
        .unwrap()
        .since,
        400_000
    );
    let left = AwayMemory { since: Some(1000) };
    assert_eq!(
        step_away(left, here(), 9000).change,
        Some(dawsha_system::away::AwayChange {
            away: false,
            since: 1000
        })
    );
}

#[test]
fn catch_up_lists_needs_unread_done_and_failed_ci_in_the_right_order() {
    let sessions = [
        session("done", CatchUpState::Done),
        CatchUpSession {
            ci_failed: "build 8812 failed".into(),
            ..session("ci", CatchUpState::Idle)
        },
        CatchUpSession {
            state: CatchUpState::Needs,
            since: 120_000,
            ..session("needs", CatchUpState::Idle)
        },
        session("quiet", CatchUpState::Idle),
        CatchUpSession {
            state: CatchUpState::Done,
            unread: true,
            ..session("unread", CatchUpState::Done)
        },
    ];
    let rows = catch_up_rows(&sessions, 2_400_000);
    assert_eq!(
        rows.iter().map(|row| row.kind).collect::<Vec<_>>(),
        vec![CatchUpKind::Needs, CatchUpKind::Done, CatchUpKind::Ci]
    );
    assert_eq!(rows[0].label, "Needs you · 38m");
    assert_eq!(rows[1].pane_id, "unread");
    assert_eq!(rows[2].what, "build 8812 failed");
}

#[test]
fn headline_and_visibility_follow_the_twenty_minute_rule() {
    let rows = catch_up_rows(
        &[CatchUpSession {
            unread: true,
            ..session("a", CatchUpState::Done)
        }],
        1,
    );
    assert_eq!(
        catch_up_headline(112 * 60_000, 5, "5h limit went from 31% to 58%"),
        "1h 52m · 5 sessions worked · 5h limit went from 31% to 58%"
    );
    assert!(catch_up_wanted(AWAY_MIN_MS, true, &rows));
    assert!(!catch_up_wanted(AWAY_MIN_MS - 1, true, &rows));
    assert!(!catch_up_wanted(AWAY_MIN_MS, false, &rows));
    assert!(!catch_up_wanted(AWAY_MIN_MS, true, &[]));
}

#[test]
fn limit_sentence_matches_electron_rounding_and_missing_values() {
    assert_eq!(
        limit_sentence(Some(31.2), Some(58.4)),
        "5h limit went from 31% to 58%"
    );
    assert_eq!(limit_sentence(Some(31.0), Some(31.0)), "");
    assert_eq!(limit_sentence(None, Some(58.0)), "");
}
