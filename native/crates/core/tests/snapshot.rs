use dawsha_core::ids::SessionId;
use dawsha_core::snapshot::{ApplyError, Cursor, Delta, Snapshot};

fn snap() -> Snapshot {
    Snapshot {
        session: SessionId(1),
        generation: 3,
        seq: 10,
        cols: 10,
        rows: 3,
        lines: vec!["a".into(), "b".into(), "c".into()],
        styles: vec![],
        cursor: Cursor { row: 2, col: 1 },
    }
}

fn delta(seq: u64, rows: Vec<(u16, &str)>) -> Delta {
    Delta {
        session: SessionId(1),
        generation: 3,
        seq,
        rows: rows.into_iter().map(|(i, t)| (i, t.to_string())).collect(),
        styles: vec![],
        cursor: Cursor { row: 0, col: 4 },
    }
}

#[test]
fn applies_changed_rows_and_cursor_into_a_new_snapshot() {
    let before = snap();
    let after = before
        .apply(&delta(11, vec![(0, "hello"), (2, "")]))
        .unwrap();
    assert_eq!(after.lines, vec!["hello", "b", ""]);
    assert_eq!(after.cursor, Cursor { row: 0, col: 4 });
    assert_eq!(after.seq, 11);
    assert_eq!(before.lines, vec!["a", "b", "c"]);
}

#[test]
fn rejects_a_gap_or_a_replay() {
    assert_eq!(
        snap().apply(&delta(12, vec![])),
        Err(ApplyError::OutOfOrder {
            expected: 11,
            got: 12
        })
    );
    assert_eq!(
        snap().apply(&delta(10, vec![])),
        Err(ApplyError::OutOfOrder {
            expected: 11,
            got: 10
        })
    );
}

#[test]
fn rejects_wrong_session_or_generation() {
    let mut d = delta(11, vec![]);
    d.session = SessionId(2);
    assert_eq!(snap().apply(&d), Err(ApplyError::WrongSession));
    let mut d = delta(11, vec![]);
    d.generation = 4;
    assert_eq!(snap().apply(&d), Err(ApplyError::WrongGeneration));
}

#[test]
fn rejects_rows_or_cursor_outside_the_screen() {
    assert_eq!(
        snap().apply(&delta(11, vec![(3, "x")])),
        Err(ApplyError::RowOutOfRange(3))
    );
    let mut d = delta(11, vec![]);
    d.cursor = Cursor { row: 3, col: 0 };
    assert_eq!(snap().apply(&d), Err(ApplyError::CursorOutOfRange));
    let mut d = delta(11, vec![]);
    d.cursor = Cursor { row: 0, col: 11 };
    assert_eq!(snap().apply(&d), Err(ApplyError::CursorOutOfRange));
}

#[test]
fn cursor_may_sit_just_past_the_last_column() {
    let mut d = delta(11, vec![]);
    d.cursor = Cursor { row: 2, col: 10 };
    assert!(snap().apply(&d).is_ok());
}

#[test]
fn blank_builds_empty_lines() {
    let s = Snapshot::blank(SessionId(9), 1, 4, 2);
    assert_eq!(
        (s.lines.len(), s.seq, s.cursor),
        (2, 0, Cursor { row: 0, col: 0 })
    );
    assert!(s.lines.iter().all(|l| l.is_empty()));
}

#[test]
fn deltas_carry_row_styles() {
    use dawsha_core::style::{Color, Look, Run};
    let run = Run {
        len: 1,
        look: Look {
            fg: Color::Indexed(2),
            ..Look::default()
        },
    };
    let mut d = delta(11, vec![(1, "B")]);
    d.styles = vec![vec![run]];
    let after = snap().apply(&d).expect("applies");
    assert_eq!(after.styles.len(), 3);
    assert_eq!(after.styles[1], vec![run]);
    assert!(after.styles[0].is_empty());
    let cleared = after.apply(&delta(12, vec![(1, "B")])).expect("applies");
    assert!(
        cleared.styles[1].is_empty(),
        "a row sent without runs becomes plain"
    );
}
