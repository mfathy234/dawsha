use dawsha_editor::indent::{indent, indent_rules, outdent, IndentRules};
use dawsha_editor::{Editor, Selection, Selections};
use dawsha_files::{EditorConfigRules, IndentStyle};

fn spaces(width: usize) -> IndentRules {
    IndentRules {
        unit: " ".repeat(width),
        tab_size: width,
    }
}

fn tabs() -> IndentRules {
    IndentRules {
        unit: "\t".to_string(),
        tab_size: 4,
    }
}

#[test]
fn editorconfig_space_style_uses_the_indent_size() {
    let rules = EditorConfigRules {
        indent_style: Some(IndentStyle::Space),
        indent_size: Some(2),
        tab_width: None,
        ..Default::default()
    };
    assert_eq!(indent_rules(&rules), Some(spaces(2)));
}

#[test]
fn editorconfig_tab_style_indents_with_tabs_at_the_tab_width() {
    let rules = EditorConfigRules {
        indent_style: Some(IndentStyle::Tab),
        indent_size: Some(2),
        tab_width: Some(8),
        ..Default::default()
    };
    assert_eq!(
        indent_rules(&rules),
        Some(IndentRules {
            unit: "\t".to_string(),
            tab_size: 8
        })
    );
}

#[test]
fn a_tab_width_alone_sets_spaces_of_that_width() {
    let rules = EditorConfigRules {
        tab_width: Some(8),
        ..Default::default()
    };
    assert_eq!(indent_rules(&rules), Some(spaces(8)));
}

#[test]
fn editorconfig_without_indentation_settings_gives_no_rules() {
    assert_eq!(indent_rules(&EditorConfigRules::default()), None);
    let out_of_range = EditorConfigRules {
        indent_size: Some(0),
        ..Default::default()
    };
    assert_eq!(indent_rules(&out_of_range), None);
}

#[test]
fn default_rules_are_four_spaces() {
    assert_eq!(IndentRules::default(), spaces(4));
}

#[test]
fn indent_adds_a_unit_to_every_selected_line() {
    let mut editor = Editor::from_text("a\nb");
    editor.set_selections(Selections::single(Selection { anchor: 0, head: 3 }));
    let edit = indent(editor.buffer(), editor.selections(), &spaces(4));
    editor.apply(edit).expect("indent");
    assert_eq!(editor.text(), "    a\n    b");
}

#[test]
fn a_caret_indents_to_the_next_tab_stop_with_spaces() {
    let mut editor = Editor::from_text("ab");
    editor.set_selections(Selections::at(1));
    let edit = indent(editor.buffer(), editor.selections(), &spaces(4));
    editor.apply(edit).expect("indent");
    assert_eq!(editor.text(), "a   b");
    assert_eq!(editor.selections().primary().head, 4);
}

#[test]
fn a_caret_indent_with_tabs_inserts_a_tab() {
    let mut editor = Editor::from_text("ab");
    editor.set_selections(Selections::at(1));
    let edit = indent(editor.buffer(), editor.selections(), &tabs());
    editor.apply(edit).expect("indent");
    assert_eq!(editor.text(), "a\tb");
}

#[test]
fn outdent_removes_a_tab_or_up_to_a_tab_stop_of_spaces() {
    let mut editor = Editor::from_text("    a\n\tb\n c");
    editor.set_selections(Selections::single(Selection {
        anchor: 0,
        head: editor.buffer().len_chars(),
    }));
    let edit = outdent(editor.buffer(), editor.selections(), &spaces(4));
    editor.apply(edit).expect("outdent");
    assert_eq!(editor.text(), "a\nb\nc");
}

#[test]
fn a_selection_ending_at_a_line_start_leaves_that_line_alone() {
    let mut editor = Editor::from_text("a\nb");
    editor.set_selections(Selections::single(Selection { anchor: 0, head: 2 }));
    let edit = indent(editor.buffer(), editor.selections(), &spaces(2));
    editor.apply(edit).expect("indent");
    assert_eq!(editor.text(), "  a\nb");
}

#[test]
fn indenting_then_undoing_restores_the_text() {
    let mut editor = Editor::from_text("a\nb");
    editor.set_selections(Selections::single(Selection { anchor: 0, head: 3 }));
    let edit = indent(editor.buffer(), editor.selections(), &tabs());
    editor.apply(edit).expect("indent");
    editor.undo().expect("undo");
    assert_eq!(editor.text(), "a\nb");
}
