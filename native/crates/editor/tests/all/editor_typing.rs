use dawsha_editor::motion::Motion;
use dawsha_editor::{Editor, Selection, Selections};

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
fn backspace_removes_a_whole_emoji_cluster() {
    let mut editor = Editor::from_text("a👨\u{200D}👩\u{200D}👧");
    editor.move_cursors(Motion::End, false);
    editor.delete_backward().expect("backspace");
    assert_eq!(editor.text(), "a");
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

#[test]
fn composed_text_replaces_the_selection_once_and_one_undo_restores_it() {
    let mut editor = Editor::from_text("old name");
    editor.insert_text("x").expect("type");
    editor.select_all();
    editor.insert_composed("日本").expect("compose");
    assert_eq!(editor.text(), "日本");
    assert!(editor.undo().expect("undo"));
    assert_eq!(editor.text(), "xold name");
}
