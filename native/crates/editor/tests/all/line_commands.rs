use dawsha_editor::language::Language;
use dawsha_editor::lines::{delete_lines, duplicate_lines, move_lines, toggle_comment};
use dawsha_editor::{Editor, Selection, Selections};

fn select(editor: &mut Editor, anchor: usize, head: usize) {
    editor.set_selections(Selections::single(Selection { anchor, head }));
}

fn run(editor: &mut Editor, edit: dawsha_editor::Edit) {
    editor.apply(edit).expect("command should apply");
}

#[test]
fn duplicating_the_last_line_without_a_break_keeps_the_text_whole() {
    let mut editor = Editor::from_text("x\nlast");
    editor.set_selections(Selections::at(3));
    let edit = duplicate_lines(editor.buffer(), editor.selections(), true);
    run(&mut editor, edit);
    assert_eq!(editor.text(), "x\nlast\nlast");
}

#[test]
fn a_block_of_lines_moves_as_one_and_keeps_its_selection() {
    let mut editor = Editor::from_text("a\nb\nc\nd");
    select(&mut editor, 0, 3);
    let edit = move_lines(editor.buffer(), editor.selections(), true);
    run(&mut editor, edit);
    assert_eq!(editor.text(), "c\na\nb\nd");
    assert_eq!(editor.selections().primary().range(), 2..5);
}

#[test]
fn moving_past_the_edge_does_nothing() {
    let mut editor = Editor::from_text("a\nb");
    editor.set_selections(Selections::at(0));
    let edit = move_lines(editor.buffer(), editor.selections(), false);
    assert!(edit.is_empty());
    let mut bottom = Editor::from_text("a\nb");
    bottom.set_selections(Selections::at(2));
    let edit = move_lines(bottom.buffer(), bottom.selections(), true);
    assert!(edit.is_empty());
}

#[test]
fn deleting_the_last_line_moves_the_caret_to_the_new_last_line() {
    let mut editor = Editor::from_text("a\nb\nc");
    editor.set_selections(Selections::at(4));
    let edit = delete_lines(editor.buffer(), editor.selections());
    run(&mut editor, edit);
    assert_eq!(editor.text(), "a\nb");
    assert_eq!(editor.selections().primary().head, 2);
}

#[test]
fn deleting_every_line_leaves_one_empty_line() {
    let mut editor = Editor::from_text("only");
    let edit = delete_lines(editor.buffer(), editor.selections());
    run(&mut editor, edit);
    assert_eq!(editor.text(), "");
}

#[test]
fn line_comment_uses_the_language_token_at_the_shallowest_indent() {
    let mut editor = Editor::from_text("a\n  b");
    select(&mut editor, 0, 6);
    let edit = toggle_comment(editor.buffer(), editor.selections(), Language::TypeScript);
    run(&mut editor, edit);
    assert_eq!(editor.text(), "// a\n//   b");
    let mut again = editor.clone();
    again.set_selections(Selections::single(Selection {
        anchor: 0,
        head: again.buffer().len_chars(),
    }));
    let edit = toggle_comment(again.buffer(), again.selections(), Language::TypeScript);
    run(&mut again, edit);
    assert_eq!(again.text(), "a\n  b");
}

#[test]
fn block_comment_wraps_and_unwraps_css() {
    let mut editor = Editor::from_text("a{}");
    select(&mut editor, 0, 3);
    let edit = toggle_comment(editor.buffer(), editor.selections(), Language::Css);
    run(&mut editor, edit);
    assert_eq!(editor.text(), "/* a{} */");
    let end = editor.buffer().len_chars();
    select(&mut editor, 0, end);
    let edit = toggle_comment(editor.buffer(), editor.selections(), Language::Css);
    run(&mut editor, edit);
    assert_eq!(editor.text(), "a{}");
}
