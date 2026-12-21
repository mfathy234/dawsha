mod common;

use common::Lcg;
use dawsha_editor::{Buffer, Change, EditError, Position};

#[test]
fn lines_split_only_on_newlines() {
    let buffer = Buffer::new("ab\ncd\n\nef");
    assert_eq!(buffer.line_count(), 4);
    assert_eq!(buffer.line(0).as_deref(), Some("ab"));
    assert_eq!(buffer.line(2).as_deref(), Some(""));
    assert_eq!(buffer.line(3).as_deref(), Some("ef"));
    assert_eq!(buffer.line(4), None);
}

#[test]
fn unicode_line_separators_do_not_start_new_lines() {
    let buffer = Buffer::new("a\u{2028}b\u{0085}c\u{000B}d");
    assert_eq!(buffer.line_count(), 1);
    assert_eq!(buffer.len_chars(), 7);
}

#[test]
fn an_empty_buffer_has_one_empty_line() {
    let buffer = Buffer::new("");
    assert_eq!(buffer.line_count(), 1);
    assert_eq!(buffer.line(0).as_deref(), Some(""));
}

#[test]
fn offsets_and_positions_convert_both_ways() {
    let buffer = Buffer::new("ab\ncd\n\nef");
    assert_eq!(buffer.position_of(2), Position { line: 0, column: 2 });
    assert_eq!(buffer.position_of(3), Position { line: 1, column: 0 });
    assert_eq!(buffer.position_of(6), Position { line: 2, column: 0 });
    assert_eq!(buffer.offset_of(Position { line: 1, column: 1 }), 4);
    assert_eq!(
        buffer.offset_of(Position { line: 1, column: 9 }),
        5,
        "a column past the end clamps to the line end"
    );
    assert_eq!(
        buffer.offset_of(Position { line: 9, column: 0 }),
        7,
        "a line past the end clamps to the last line"
    );
    assert_eq!(buffer.position_of(999), Position { line: 3, column: 2 });
}

#[test]
fn arabic_offsets_are_characters_and_bytes_differ() {
    let buffer = Buffer::new("مa\nب");
    assert_eq!(buffer.char_to_byte(1), 2);
    assert_eq!(buffer.byte_to_char(2), 1);
    assert_eq!(buffer.line_len(0), Some(2));
    assert_eq!(buffer.position_of(3), Position { line: 1, column: 0 });
}

#[test]
fn utf16_columns_count_surrogate_pairs_as_two() {
    let buffer = Buffer::new("a😀b");
    assert_eq!(buffer.utf16_column(Position { line: 0, column: 2 }), 3);
    assert_eq!(buffer.column_from_utf16(0, 1), 1);
    assert_eq!(buffer.column_from_utf16(0, 3), 2);
    assert_eq!(buffer.column_from_utf16(0, 99), 3);
}

#[test]
fn replacing_text_with_newlines_updates_the_lines() {
    let mut buffer = Buffer::new("ab\ncd");
    let removed = buffer.replace(2, 2, "X\nY").expect("edit should apply");
    assert_eq!(removed, "");
    assert_eq!(buffer.text(), "abX\nY\ncd");
    assert_eq!(buffer.line_count(), 3);
    assert_eq!(buffer.line(1).as_deref(), Some("Y"));
    assert_eq!(buffer.line(2).as_deref(), Some("cd"));
    let removed = buffer.replace(3, 6, "").expect("delete should apply");
    assert_eq!(removed, "\nY\n");
    assert_eq!(buffer.text(), "abXcd");
    assert_eq!(buffer.line_count(), 1);
}

#[test]
fn inserted_carriage_returns_become_line_feeds() {
    let mut buffer = Buffer::new("");
    buffer
        .replace(0, 0, "x\r\ny\rz")
        .expect("insert should apply");
    assert_eq!(buffer.text(), "x\ny\nz");
    assert_eq!(buffer.line_count(), 3);
}

#[test]
fn edits_outside_the_buffer_are_refused() {
    let mut buffer = Buffer::new("abc");
    assert_eq!(buffer.replace(2, 9, ""), Err(EditError::OutOfRange));
    assert_eq!(buffer.replace(3, 1, ""), Err(EditError::OutOfRange));
    assert_eq!(buffer.text(), "abc");
}

#[test]
fn apply_takes_non_overlapping_changes_in_original_coordinates() {
    let mut buffer = Buffer::new("a b c");
    let changes = vec![
        Change {
            start: 0,
            end: 1,
            text: "AA".to_string(),
        },
        Change {
            start: 4,
            end: 5,
            text: "CC\nC".to_string(),
        },
    ];
    buffer.apply(&changes).expect("changes should apply");
    assert_eq!(buffer.text(), "AA b CC\nC");
    assert_eq!(buffer.line_count(), 2);
}

#[test]
fn line_index_stays_right_through_random_edits() {
    let mut rng = Lcg(7);
    let mut buffer = Buffer::new("seed\nline");
    let pieces = ["", "x", "\n", "\n\n", "مرحبا", "😀\n", "ab\ncd", "\u{2028}"];
    for _ in 0..400 {
        let len = buffer.len_chars();
        let start = (rng.next() as usize) % (len + 1);
        let end = (start + (rng.next() as usize) % 4).min(len);
        let text = pieces[(rng.next() as usize) % pieces.len()];
        buffer
            .replace(start, end, text)
            .expect("in-range edit should apply");
        let text_now = buffer.text();
        assert_eq!(buffer.line_count(), text_now.split('\n').count());
        for (index, line) in text_now.split('\n').enumerate() {
            assert_eq!(buffer.line(index).as_deref(), Some(line));
        }
    }
}
