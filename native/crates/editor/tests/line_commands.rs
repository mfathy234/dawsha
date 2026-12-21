use dawsha_editor::language::{language_for_path, Language};
use dawsha_editor::lines::{delete_lines, duplicate_lines, move_lines, toggle_comment};
use dawsha_editor::{Editor, Selection, Selections};

fn select(editor: &mut Editor, anchor: usize, head: usize) {
    editor.set_selections(Selections::single(Selection { anchor, head }));
}

fn run(editor: &mut Editor, edit: dawsha_editor::Edit) {
    editor.apply(edit).expect("command should apply");
}

#[test]
fn duplicate_down_copies_the_line_and_the_caret_follows_the_copy() {
    let mut editor = Editor::from_text("a\nb");
    editor.set_selections(Selections::at(0));
    let edit = duplicate_lines(editor.buffer(), editor.selections(), true);
    run(&mut editor, edit);
    assert_eq!(editor.text(), "a\na\nb");
    assert_eq!(editor.selections().primary().head, 2);
}

#[test]
fn duplicate_up_copies_the_line_above_and_the_caret_stays_on_the_original() {
    let mut editor = Editor::from_text("a\nb");
    editor.set_selections(Selections::at(0));
    let edit = duplicate_lines(editor.buffer(), editor.selections(), false);
    run(&mut editor, edit);
    assert_eq!(editor.text(), "a\na\nb");
    assert_eq!(editor.selections().primary().head, 2);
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
fn move_down_swaps_with_the_next_line_and_the_caret_moves_with_it() {
    let mut editor = Editor::from_text("a\nb\nc");
    editor.set_selections(Selections::at(0));
    let edit = move_lines(editor.buffer(), editor.selections(), true);
    run(&mut editor, edit);
    assert_eq!(editor.text(), "b\na\nc");
    assert_eq!(editor.selections().primary().head, 2);
}

#[test]
fn move_up_swaps_with_the_line_above() {
    let mut editor = Editor::from_text("a\nb\nc");
    editor.set_selections(Selections::at(2));
    let edit = move_lines(editor.buffer(), editor.selections(), false);
    run(&mut editor, edit);
    assert_eq!(editor.text(), "b\na\nc");
    assert_eq!(editor.selections().primary().head, 0);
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
fn delete_line_removes_its_break_and_the_caret_lands_on_the_next_line() {
    let mut editor = Editor::from_text("a\nb\nc");
    editor.set_selections(Selections::at(3));
    let edit = delete_lines(editor.buffer(), editor.selections());
    run(&mut editor, edit);
    assert_eq!(editor.text(), "a\nc");
    assert_eq!(editor.selections().primary().head, 2);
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
fn hash_comments_python_and_skips_blank_lines() {
    let mut editor = Editor::from_text("x = 1\n\ny = 2");
    let end = editor.buffer().len_chars();
    select(&mut editor, 0, end);
    let edit = toggle_comment(editor.buffer(), editor.selections(), Language::Python);
    run(&mut editor, edit);
    assert_eq!(editor.text(), "# x = 1\n\n# y = 2");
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

#[test]
fn plain_text_has_no_comment_token() {
    let mut editor = Editor::from_text("x");
    let edit = toggle_comment(editor.buffer(), editor.selections(), Language::Plain);
    assert!(edit.is_empty());
    run(&mut editor, edit);
    assert_eq!(editor.text(), "x");
}

#[test]
fn file_names_pick_their_language() {
    assert_eq!(language_for_path("src/App.tsx"), Language::Tsx);
    assert_eq!(language_for_path("C:\\repo\\Program.cs"), Language::CSharp);
    assert_eq!(language_for_path("tools/run.PY"), Language::Python);
    assert_eq!(language_for_path("Dockerfile"), Language::Shell);
    assert_eq!(language_for_path("notes"), Language::Plain);
    assert_eq!(language_for_path("lib.rs"), Language::Rust);
}
