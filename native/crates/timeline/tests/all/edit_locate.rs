//! Ports tests/unit/editLocate.test.ts: placing edits in a file, and reading the change an edit call made.

use dawsha_timeline::{locate_edits, EditChange, EditPiece, LocatableEdit};
use std::collections::BTreeMap;

fn piece(text: &str) -> EditPiece {
    EditPiece {
        text: text.into(),
        ..EditPiece::default()
    }
}

fn edit(at: i64, pieces: &[&str]) -> LocatableEdit {
    LocatableEdit {
        at,
        change: Some(EditChange {
            pieces: pieces.iter().map(|text| piece(text)).collect(),
            ..EditChange::default()
        }),
    }
}

fn lines_of(owners: &BTreeMap<usize, usize>, index: usize) -> Vec<usize> {
    owners
        .iter()
        .filter(|(_, owner)| **owner == index)
        .map(|(line, _)| *line)
        .collect()
}

fn file() -> String {
    ["one", "two", "three", "four", "five", "six"].join("\n")
}

#[test]
fn finds_text_in_a_crlf_file_with_the_lines_the_editor_shows() {
    let crlf = "one\r\ntwo\r\nthree\r\nfour\r\n";
    assert_eq!(
        lines_of(&locate_edits(crlf, &[edit(1, &["two\nthree"])]).owners, 0),
        vec![2, 3]
    );
    assert_eq!(
        lines_of(
            &locate_edits(&file(), &[edit(1, &["two\r\nthree"])]).owners,
            0
        ),
        vec![2, 3]
    );
}

#[test]
fn gives_each_edit_its_own_lines_and_keeps_the_later_edit_where_they_overlap() {
    let result = locate_edits(
        &file(),
        &[edit(1, &["two\nthree"]), edit(2, &["three\nfour"])],
    );
    assert_eq!(lines_of(&result.owners, 1), vec![3, 4]);
    assert_eq!(lines_of(&result.owners, 0), vec![2]);
}

#[test]
fn uses_patch_context_to_tell_identical_added_lines_apart() {
    let current = [
        "function a() {",
        "  return 1",
        "}",
        "function b() {",
        "  return 1",
        "}",
    ]
    .join("\n");
    let change = EditChange {
        pieces: vec![EditPiece {
            text: "  return 1".into(),
            before: Some("function b() {".into()),
            after: Some("}".into()),
            all: false,
        }],
        ..EditChange::default()
    };
    assert_eq!(
        lines_of(
            &locate_edits(
                &current,
                &[LocatableEdit {
                    at: 1,
                    change: Some(change)
                }]
            )
            .owners,
            0
        ),
        vec![5]
    );
}
