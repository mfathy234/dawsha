use dawsha_editor::{Editor, Selection, Selections};

#[test]
fn control_d_selects_word_then_adds_case_sensitive_whole_word_matches() {
    let mut editor = Editor::from_text("Cat cat catapult Cat");
    editor.set_selections(Selections::at(1));

    editor.add_selection_to_next_find_match();
    assert_eq!(selected_texts(&editor), vec!["Cat"]);

    editor.add_selection_to_next_find_match();
    assert_eq!(selected_texts(&editor), vec!["Cat", "Cat"]);
    assert_eq!(editor.selections().len(), 2);

    editor.add_selection_to_next_find_match();
    assert_eq!(editor.selections().len(), 2);
}

#[test]
fn control_d_wraps_to_the_next_unselected_match() {
    let mut editor = Editor::from_text("one two one");
    editor.set_selections(Selections::single(Selection { anchor: 0, head: 3 }));

    editor.add_selection_to_next_find_match();
    assert_eq!(selected_texts(&editor), vec!["one", "one"]);
    editor.add_selection_to_next_find_match();
    assert_eq!(editor.selections().len(), 2);
}

#[test]
fn control_shift_l_selects_every_case_sensitive_occurrence() {
    let mut editor = Editor::from_text("word WORD word");
    editor.set_selections(Selections::at(1));

    editor.select_all_occurrences();

    assert_eq!(selected_texts(&editor), vec!["word", "word"]);
}

#[test]
fn occurrence_commands_support_arabic_words_after_emoji() {
    let mut editor = Editor::from_text("😀 سلام ثم سلامة ثم سلام");
    editor.set_selections(Selections::at(3));

    editor.add_selection_to_next_find_match();
    assert_eq!(selected_texts(&editor), vec!["سلام"]);
    editor.add_selection_to_next_find_match();
    assert_eq!(selected_texts(&editor), vec!["سلام", "سلام"]);
}

fn selected_texts(editor: &Editor) -> Vec<String> {
    editor
        .selections()
        .items()
        .iter()
        .map(|selection| editor.buffer().slice(selection.start(), selection.end()))
        .collect()
}

#[test]
fn select_all_occurrences_is_noop_without_a_word() {
    let mut editor = Editor::from_text("");
    editor.set_selections(Selections::at(0));
    editor.select_all_occurrences();
    assert_eq!(editor.selections().items(), &[Selection::cursor(0)]);
}
