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
fn indent_adds_a_unit_to_every_selected_line() {
    let mut editor = Editor::from_text("a\nb");
    editor.set_selections(Selections::single(Selection { anchor: 0, head: 3 }));
    let edit = indent(editor.buffer(), editor.selections(), &spaces(4));
    editor.apply(edit).expect("indent");
    assert_eq!(editor.text(), "    a\n    b");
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
fn indenting_then_undoing_restores_the_text() {
    let mut editor = Editor::from_text("a\nb");
    editor.set_selections(Selections::single(Selection { anchor: 0, head: 3 }));
    let edit = indent(editor.buffer(), editor.selections(), &tabs());
    editor.apply(edit).expect("indent");
    editor.undo().expect("undo");
    assert_eq!(editor.text(), "a\nb");
}
