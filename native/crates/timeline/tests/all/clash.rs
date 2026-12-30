//! Two sessions and one file.

use dawsha_timeline::clash::{by_file, clashes, file_key, holds, Quiet, Uncommitted, Writer};
use dawsha_timeline::{EditChange, EditPiece, LocatableEdit};

fn edit(at: i64, old: &str, new: &str) -> LocatableEdit {
    LocatableEdit {
        at,
        change: Some(EditChange {
            pieces: vec![EditPiece {
                text: new.into(),
                ..EditPiece::default()
            }],
            replaced: vec![old.into()],
            ..EditChange::default()
        }),
    }
}

fn writer(session: u64, edits: Vec<LocatableEdit>) -> Writer {
    Writer {
        session,
        edits,
        committed_at: None,
    }
}

#[test]
fn a_change_written_over_by_the_other_session_is_on_the_same_lines() {
    let file = "start\nlet total = sum - coupon;\nend";
    let writers = [
        writer(1, vec![edit(1, "let total = 0;", "let total = sum;")]),
        writer(
            2,
            vec![edit(2, "let total = sum;", "let total = sum - coupon;")],
        ),
    ];
    let holds = holds(Some(file), &Uncommitted::All, &writers);
    let found = clashes(&holds);
    assert_eq!(found.len(), 1);
    assert_eq!(found[0].shared.iter().copied().collect::<Vec<_>>(), vec![2]);
}

#[test]
fn changes_on_different_lines_stay_apart_wherever_the_lines_have_moved() {
    let file = "new top\nnew top two\nalpha changed\nmiddle\nomega changed";
    let writers = [
        writer(1, vec![edit(1, "alpha", "alpha changed")]),
        writer(2, vec![edit(2, "omega", "omega changed")]),
    ];
    let holds = holds(Some(file), &Uncommitted::All, &writers);
    assert_eq!(holds[0].lines.iter().copied().collect::<Vec<_>>(), vec![3]);
    assert_eq!(holds[1].lines.iter().copied().collect::<Vec<_>>(), vec![5]);
    let found = clashes(&holds);
    assert!(found[0].shared.is_empty());
    assert!(found[0].known);
}

#[test]
fn a_committed_or_undone_change_no_longer_counts() {
    let writers = [
        writer(1, vec![edit(1, "alpha", "alpha changed")]),
        writer(2, vec![edit(2, "omega", "omega changed")]),
    ];
    let committed = Uncommitted::Lines([2].into());
    let file = "alpha changed\nomega changed";
    assert_eq!(holds(Some(file), &committed, &writers).len(), 1);
    let undone = "alpha\nomega changed";
    assert_eq!(holds(Some(undone), &Uncommitted::All, &writers).len(), 1);
}

#[test]
fn separate_worktrees_are_separate_files() {
    let edits = vec![
        (1, file_key(r"C:\work\app\src\a.rs"), edit(1, "one", "two")),
        (
            2,
            file_key(r"C:\work\app-wt\src\a.rs"),
            edit(2, "one", "two"),
        ),
    ];
    assert!(by_file(edits).is_empty());
}

#[test]
fn a_warning_put_away_returns_only_with_a_newer_change_after_that_day() {
    let quiet = Quiet {
        day: 10,
        stamp: 100,
    };
    assert!(quiet.hides(10, 200));
    assert!(quiet.hides(11, 100));
    assert!(!quiet.hides(11, 101));
}
