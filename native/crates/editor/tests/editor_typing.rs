use dawsha_editor::motion::Motion;
use dawsha_editor::{Editor, Position, Selection, Selections};

#[test]
fn typed_characters_coalesce_into_one_undo_step() {
    let mut editor = Editor::from_text("");
    editor.insert_text("a").expect("type");
    editor.insert_text("b").expect("type");
    editor.insert_text("c").expect("type");
    assert!(editor.undo().expect("undo"));
    assert_eq!(editor.text(), "");
    assert!(editor.redo().expect("redo"));
    assert_eq!(editor.text(), "abc");
}

#[test]
fn a_pause_starts_a_new_undo_step() {
    let mut editor = Editor::from_text("");
    editor.insert_text("a").expect("type");
    editor.insert_text("b").expect("type");
    editor.break_undo_group();
    editor.insert_text("c").expect("type");
    editor.undo().expect("undo");
    assert_eq!(editor.text(), "ab");
}

#[test]
fn a_cursor_jump_starts_a_new_undo_step() {
    let mut editor = Editor::from_text("");
    editor.insert_text("a").expect("type");
    editor.insert_text("b").expect("type");
    editor.move_cursors(Motion::Left, false);
    editor.insert_text("X").expect("type");
    assert_eq!(editor.text(), "aXb");
    editor.undo().expect("undo");
    assert_eq!(editor.text(), "ab");
}

#[test]
fn undo_with_nothing_to_undo_reports_false() {
    let mut editor = Editor::from_text("x");
    assert!(!editor.undo().expect("undo"));
    assert!(!editor.redo().expect("redo"));
}

#[test]
fn every_cursor_types_and_the_carets_move_past_their_text() {
    let mut editor = Editor::from_text("a\nb");
    editor.set_selections(Selections::from_list(
        vec![Selection::cursor(0), Selection::cursor(2)],
        0,
    ));
    editor.insert_text("> ").expect("type");
    assert_eq!(editor.text(), "> a\n> b");
    assert_eq!(editor.selections().len(), 2);
    assert_eq!(editor.selections().items()[1].head, 6);
}

#[test]
fn overlapping_cursors_merge_into_one() {
    let items = vec![
        Selection::cursor(3),
        Selection::cursor(3),
        Selection { anchor: 1, head: 4 },
    ];
    let merged = Selections::from_list(items, 0);
    assert_eq!(merged.len(), 1);
    assert_eq!(merged.primary().range(), 1..4);
}

#[test]
fn typing_over_a_selection_replaces_it() {
    let mut editor = Editor::from_text("hello world");
    editor.set_selections(Selections::single(Selection { anchor: 0, head: 5 }));
    editor.insert_text("bye").expect("type");
    assert_eq!(editor.text(), "bye world");
    assert!(editor.selections().primary().is_empty());
    assert_eq!(editor.selections().primary().head, 3);
}

#[test]
fn backspace_removes_a_whole_emoji_cluster() {
    let mut editor = Editor::from_text("a👨\u{200D}👩\u{200D}👧");
    editor.move_cursors(Motion::End, false);
    editor.delete_backward().expect("backspace");
    assert_eq!(editor.text(), "a");
}

#[test]
fn backspace_at_a_line_start_joins_the_lines() {
    let mut editor = Editor::from_text("ab\ncd");
    editor.set_selections(Selections::at(3));
    editor.delete_backward().expect("backspace");
    assert_eq!(editor.text(), "abcd");
    editor.delete_forward().expect("delete");
    assert_eq!(editor.text(), "abd");
}

#[test]
fn arabic_text_is_edited_by_character() {
    let mut editor = Editor::from_text("مرحبا");
    editor.move_cursors(Motion::End, false);
    editor.delete_backward().expect("backspace");
    assert_eq!(editor.text(), "مرحب");
}

#[test]
fn column_selection_puts_one_selection_on_each_line() {
    let mut editor = Editor::from_text("abc\ndef\nghi");
    editor.column_select(
        Position { line: 0, column: 1 },
        Position { line: 2, column: 2 },
    );
    let texts: Vec<String> = editor
        .selections()
        .items()
        .iter()
        .map(|s| editor.buffer().slice(s.start(), s.end()))
        .collect();
    assert_eq!(texts, vec!["b", "e", "h"]);
}

#[test]
fn a_column_selection_leaves_a_caret_on_lines_too_short_for_it() {
    let mut editor = Editor::from_text("abcd\nx\nabcd");
    editor.column_select(
        Position { line: 0, column: 2 },
        Position { line: 2, column: 3 },
    );
    let items = editor.selections().items();
    assert_eq!(items.len(), 3);
    assert_eq!(items[1], Selection::cursor(6));
}

#[test]
fn select_word_and_select_line_cover_the_text_under_the_caret() {
    let mut editor = Editor::from_text("foo bar\nbaz");
    editor.set_selections(Selections::at(5));
    editor.select_word();
    assert_eq!(editor.selections().primary().range(), 4..7);
    editor.set_selections(Selections::at(9));
    editor.select_line();
    assert_eq!(editor.selections().primary().range(), 8..11);
}

#[test]
fn select_all_covers_the_whole_text() {
    let mut editor = Editor::from_text("a\nb");
    editor.select_all();
    assert_eq!(editor.selections().primary().range(), 0..3);
}

#[test]
fn add_cursor_below_keeps_the_column_when_it_can() {
    let mut editor = Editor::from_text("abc\nd\nefg");
    editor.set_selections(Selections::at(2));
    editor.add_cursor_vertical(1);
    assert_eq!(editor.selections().len(), 2);
    editor.add_cursor_vertical(1);
    assert_eq!(editor.selections().len(), 3);
    assert_eq!(editor.selections().items()[2].head, 7);
}

#[test]
fn shift_movement_extends_the_selection() {
    let mut editor = Editor::from_text("abc");
    editor.move_cursors(Motion::Right, true);
    editor.move_cursors(Motion::Right, true);
    assert_eq!(editor.selections().primary().range(), 0..2);
    editor.move_cursors(Motion::Left, false);
    assert!(editor.selections().primary().is_empty());
}

#[test]
fn saving_clears_the_dirty_flag_until_the_text_changes_again() {
    let mut editor = Editor::from_text("a");
    assert!(!editor.is_dirty());
    editor.insert_text("b").expect("type");
    assert!(editor.is_dirty());
    editor.mark_saved();
    assert!(!editor.is_dirty());
    editor.undo().expect("undo");
    assert!(editor.is_dirty());
    editor.redo().expect("redo");
    assert!(!editor.is_dirty());
}

#[test]
fn an_edit_made_after_undoing_past_the_save_stays_dirty() {
    let mut editor = Editor::from_text("a");
    editor.insert_text("b").expect("type");
    editor.mark_saved();
    editor.undo().expect("undo");
    editor.insert_text("c").expect("type");
    editor.undo().expect("undo");
    assert!(editor.is_dirty());
}
