use crate::support::{temp_folder, write};
use dawsha_files::{editor_config, save_with_rules, EditorConfigRules, EndOfLine};

fn rules_for(root: &std::path::Path, rel: &str) -> EditorConfigRules {
    editor_config(&root.to_string_lossy(), rel)
}

#[test]
fn a_file_outside_the_project_gets_no_rules() {
    let root = temp_folder("editorconfig-outside");
    write(&root, ".editorconfig", "[*]\nindent_size = 4\n");
    assert_eq!(
        rules_for(&root, "../elsewhere.txt"),
        EditorConfigRules::default()
    );
}

#[test]
fn oversized_or_out_of_range_sizes_are_ignored() {
    let root = temp_folder("editorconfig-size");
    write(
        &root,
        ".editorconfig",
        "[*]\nindent_size = 999\ntab_width = 0\n",
    );
    write(&root, "a.txt", "x");
    let rules = rules_for(&root, "a.txt");
    assert_eq!(rules.indent_size, None);
    assert_eq!(rules.tab_width, None);
}

#[test]
fn save_follows_the_line_ending_rule_or_keeps_the_file_uniform() {
    let crlf = EditorConfigRules {
        end_of_line: Some(EndOfLine::Crlf),
        ..Default::default()
    };
    assert_eq!(save_with_rules("a\nb\n", "x", &crlf), "a\r\nb\r\n");
    assert_eq!(
        save_with_rules("a\nb", "x\r\ny\r\n", &EditorConfigRules::default()),
        "a\r\nb"
    );
    assert_eq!(
        save_with_rules("a\nb", "x\ny\r\n", &EditorConfigRules::default()),
        "a\nb"
    );
}

#[test]
fn save_trims_trailing_whitespace_and_fixes_the_final_newline() {
    let trim = EditorConfigRules {
        trim_trailing_whitespace: Some(true),
        insert_final_newline: Some(true),
        ..Default::default()
    };
    assert_eq!(
        save_with_rules("one  \ttwo \nthree  ", "orig\n", &trim),
        "one  \ttwo\nthree\n"
    );
    let no_final = EditorConfigRules {
        insert_final_newline: Some(false),
        ..Default::default()
    };
    assert_eq!(save_with_rules("text\n\n\n", "orig", &no_final), "text");
}

#[test]
fn save_returns_the_text_unchanged_when_nothing_differs() {
    let rules = EditorConfigRules {
        end_of_line: Some(EndOfLine::Lf),
        ..Default::default()
    };
    assert_eq!(save_with_rules("same", "same", &rules), "same");
}
