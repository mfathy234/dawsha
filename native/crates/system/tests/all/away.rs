use dawsha_system::away::{catch_up_rows, CatchUpKind, CatchUpSession, CatchUpState};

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
