//! Ports tests/unit/editLocate.test.ts: placing edits in a file, and reading the change an edit call made.

use dawsha_timeline::edit_change::{change_from_edit, change_from_patch, CHANGE_MAX_CHARS};
use dawsha_timeline::{locate_edits, EditChange, EditPiece, LocatableEdit};
use serde_json::json;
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
fn finds_the_lines_a_multi_line_edit_wrote() {
    let result = locate_edits(&file(), &[edit(1, &["three\nfour"])]);
    assert_eq!(lines_of(&result.owners, 0), vec![3, 4]);
    assert!(result.estimate.is_empty());
}

#[test]
fn claims_the_whole_line_when_the_edit_changed_part_of_it() {
    let result = locate_edits("const total = a + b\nreturn total", &[edit(1, &["a + b"])]);
    assert_eq!(lines_of(&result.owners, 0), vec![1]);
}

#[test]
fn does_not_claim_the_newline_around_a_block() {
    assert_eq!(
        lines_of(&locate_edits(&file(), &[edit(1, &["\nthree\n"])]).owners, 0),
        vec![3]
    );
    assert_eq!(
        lines_of(&locate_edits(&file(), &[edit(1, &["two\n"])]).owners, 0),
        vec![2]
    );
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
fn treats_an_edit_whose_text_was_overwritten_later_as_overwritten_not_as_unknown() {
    let result = locate_edits(
        "alpha\nbeta",
        &[edit(1, &["draft line"]), edit(2, &["beta"])],
    );
    assert_eq!(lines_of(&result.owners, 1), vec![2]);
    assert_eq!(result.owners.len(), 1);
    assert!(result.estimate.is_empty());
}

#[test]
fn leaves_an_ambiguous_duplicate_to_the_estimate() {
    let result = locate_edits("x = 1\nfoo()\ny = 2\nfoo()", &[edit(1, &["foo()"])]);
    assert!(result.owners.is_empty());
    assert_eq!(result.estimate.iter().copied().collect::<Vec<_>>(), vec![0]);
}

#[test]
fn uses_a_duplicate_that_a_later_edit_already_explains() {
    let result = locate_edits(
        "x = 1\nfoo()\ny = 2\nfoo()",
        &[edit(1, &["foo()"]), edit(2, &["y = 2\nfoo()"])],
    );
    assert_eq!(lines_of(&result.owners, 1), vec![3, 4]);
    assert_eq!(lines_of(&result.owners, 0), vec![2]);
}

#[test]
fn claims_every_occurrence_for_a_replace_all_edit() {
    let all = LocatableEdit {
        at: 1,
        change: Some(EditChange {
            pieces: vec![EditPiece {
                text: "foo()".into(),
                all: true,
                ..EditPiece::default()
            }],
            ..EditChange::default()
        }),
    };
    let result = locate_edits("foo()\nbar\nfoo()", &[all]);
    assert_eq!(lines_of(&result.owners, 0), vec![1, 3]);
}

#[test]
fn sends_edits_without_text_to_the_estimate_and_treats_one_that_wrote_nothing_as_done() {
    let result = locate_edits(
        &file(),
        &[
            LocatableEdit {
                at: 1,
                change: None,
            },
            edit(2, &["two", "ghost"]),
            edit(3, &[]),
        ],
    );
    assert_eq!(result.estimate.iter().copied().collect::<Vec<_>>(), vec![0]);
    assert_eq!(lines_of(&result.owners, 1), vec![2]);
}

#[test]
fn places_lines_of_a_written_file_in_order_also_when_a_person_changed_a_line_afterwards() {
    let written = EditChange {
        pieces: vec![piece("a1\na2\na3\na4\na5")],
        whole: true,
        deleted: false,
    };
    let result = locate_edits(
        "a1\na2\nA3 changed\na4\na5",
        &[LocatableEdit {
            at: 1,
            change: Some(written),
        }],
    );
    assert_eq!(lines_of(&result.owners, 0), vec![1, 2, 4, 5]);
}

#[test]
fn does_not_let_a_written_file_claim_the_lines_a_later_edit_wrote() {
    let written = EditChange {
        pieces: vec![piece("a1\na2\na3")],
        whole: true,
        deleted: false,
    };
    let result = locate_edits(
        "a1\nnew\na3",
        &[
            LocatableEdit {
                at: 1,
                change: Some(written),
            },
            edit(2, &["new"]),
        ],
    );
    assert_eq!(lines_of(&result.owners, 1), vec![2]);
    assert_eq!(lines_of(&result.owners, 0), vec![1, 3]);
}

#[test]
fn ignores_edits_made_before_the_file_was_deleted_and_written_again() {
    let deleted = LocatableEdit {
        at: 2,
        change: Some(EditChange {
            deleted: true,
            ..EditChange::default()
        }),
    };
    let fresh = LocatableEdit {
        at: 3,
        change: Some(EditChange {
            pieces: vec![piece("fresh\nfile")],
            whole: true,
            deleted: false,
        }),
    };
    let result = locate_edits("fresh\nfile", &[edit(1, &["one", "two"]), deleted, fresh]);
    assert_eq!(lines_of(&result.owners, 2), vec![1, 2]);
    assert_eq!(result.owners.len(), 2);
    assert!(result.estimate.is_empty());
}

#[test]
fn places_nothing_in_a_file_that_is_gone() {
    let deleted = LocatableEdit {
        at: 2,
        change: Some(EditChange {
            deleted: true,
            ..EditChange::default()
        }),
    };
    let result = locate_edits("", &[edit(1, &["one"]), deleted]);
    assert!(result.owners.is_empty());
    assert!(result.estimate.is_empty());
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

#[test]
fn falls_back_to_the_text_alone_when_the_context_changed_afterwards() {
    let change = EditChange {
        pieces: vec![EditPiece {
            text: "unique line".into(),
            before: Some("old context".into()),
            after: Some("other".into()),
            all: false,
        }],
        ..EditChange::default()
    };
    assert_eq!(
        lines_of(
            &locate_edits(
                "a\nunique line\nb",
                &[LocatableEdit {
                    at: 1,
                    change: Some(change)
                }]
            )
            .owners,
            0
        ),
        vec![2]
    );
}

#[test]
fn reads_an_edit_a_multi_edit_and_a_write() {
    assert_eq!(
        change_from_edit(
            "edit",
            &json!({ "file_path": "a", "old_string": "x", "new_string": "y\nz" })
        ),
        Some(EditChange {
            pieces: vec![piece("y\nz")],
            ..EditChange::default()
        })
    );
    let multi = json!({ "file_path": "a", "edits": [{ "old_string": "a", "new_string": "b" }, { "old_string": "c", "new_string": "" }, { "new_string": "d" }] });
    assert_eq!(
        change_from_edit("multiedit", &multi),
        Some(EditChange {
            pieces: vec![piece("b"), piece("d")],
            ..EditChange::default()
        })
    );
    assert_eq!(
        change_from_edit("write", &json!({ "file_path": "a", "content": "one\ntwo" })),
        Some(EditChange {
            pieces: vec![piece("one\ntwo")],
            whole: true,
            deleted: false
        })
    );
    let replace_all =
        json!({ "file_path": "a", "old_string": "x", "new_string": "y", "replace_all": true });
    assert_eq!(
        change_from_edit("edit", &replace_all),
        Some(EditChange {
            pieces: vec![EditPiece {
                text: "y".into(),
                all: true,
                ..EditPiece::default()
            }],
            ..EditChange::default()
        })
    );
}

#[test]
fn gives_nothing_for_text_too_large_to_keep_and_an_empty_change_for_a_pure_deletion() {
    assert_eq!(
        change_from_edit(
            "edit",
            &json!({ "file_path": "a", "old_string": "x", "new_string": "" })
        ),
        Some(EditChange::default())
    );
    let big = "x".repeat(CHANGE_MAX_CHARS + 1);
    assert_eq!(
        change_from_edit("write", &json!({ "file_path": "a", "content": big })),
        None
    );
}

#[test]
fn gives_one_change_per_file_added_runs_with_their_context_a_whole_new_file_and_a_deletion() {
    let patch = [
        "*** Begin Patch",
        "*** Update File: src/a.ts",
        "@@ function b",
        " function b() {",
        "-  return 1",
        "+  return 2",
        "+  // note",
        " }",
        "@@",
        " tail",
        "+extra",
        "*** Add File: src/new.ts",
        "+first",
        "+second",
        "*** Delete File: src/old.ts",
        "*** End Patch",
    ]
    .join("\n");
    let changes = change_from_patch(&patch);
    assert_eq!(changes.len(), 3);
    let run = |text: &str, before: &str, after: &str| EditPiece {
        text: text.into(),
        before: Some(before.into()),
        after: Some(after.into()),
        all: false,
    };
    assert_eq!(
        changes[0],
        Some(EditChange {
            pieces: vec![
                run("  return 2\n  // note", "function b() {", "}"),
                run("extra", "tail", "")
            ],
            ..EditChange::default()
        })
    );
    assert_eq!(
        changes[1],
        Some(EditChange {
            pieces: vec![piece("first\nsecond")],
            whole: true,
            deleted: false
        })
    );
    assert_eq!(
        changes[2],
        Some(EditChange {
            pieces: Vec::new(),
            whole: false,
            deleted: true
        })
    );
}

#[test]
fn keeps_context_before_a_codex_hunk() {
    let changes = change_from_patch(
        "*** Begin Patch\n*** Update File: src/a.ts\n@@\n ctx\n-old\n+new\n*** End Patch",
    );
    assert_eq!(
        changes[0],
        Some(EditChange {
            pieces: vec![EditPiece {
                text: "new".into(),
                before: Some("ctx".into()),
                after: Some(String::new()),
                all: false
            }],
            ..EditChange::default()
        })
    );
}
