mod common;

use common::{temp_folder, write};
use dawsha_files::{editor_config, save_with_rules, EditorConfigRules, EndOfLine, IndentStyle};

fn rules_for(root: &std::path::Path, rel: &str) -> EditorConfigRules {
    editor_config(&root.to_string_lossy(), rel)
}

#[test]
fn reads_properties_from_the_project_config() {
    let root = temp_folder("editorconfig-basic");
    write(&root, ".editorconfig", "root = true\n\n[*]\nindent_style = tab\nindent_size = 4\nend_of_line = CRLF\ninsert_final_newline = true\ntrim_trailing_whitespace = true\n");
    write(&root, "src/app.ts", "x");
    let rules = rules_for(&root, "src/app.ts");
    assert_eq!(rules.indent_style, Some(IndentStyle::Tab));
    assert_eq!(rules.indent_size, Some(4));
    assert_eq!(rules.end_of_line, Some(EndOfLine::Crlf));
    assert_eq!(rules.insert_final_newline, Some(true));
    assert_eq!(rules.trim_trailing_whitespace, Some(true));
    assert_eq!(
        rules.tab_width,
        Some(4),
        "tab_width follows indent_size when unset"
    );
}

#[test]
fn nearer_files_and_later_sections_override_farther_ones() {
    let root = temp_folder("editorconfig-nested");
    write(
        &root,
        ".editorconfig",
        "root = true\n[*]\nindent_size = 2\n[*.md]\nindent_size = 8\n",
    );
    write(&root, "pkg/.editorconfig", "[*.ts]\nindent_size = 3\n");
    write(&root, "pkg/index.ts", "x");
    write(&root, "pkg/readme.md", "x");
    write(&root, "other.ts", "x");
    assert_eq!(rules_for(&root, "pkg/index.ts").indent_size, Some(3));
    assert_eq!(rules_for(&root, "pkg/readme.md").indent_size, Some(8));
    assert_eq!(rules_for(&root, "other.ts").indent_size, Some(2));
}

#[test]
fn a_root_file_stops_the_search_and_unset_removes_a_value() {
    let root = temp_folder("editorconfig-root");
    write(&root, ".editorconfig", "[*]\nindent_style = space\n");
    write(
        &root,
        "sub/.editorconfig",
        "root = true\n[*]\nindent_style = unset\n",
    );
    write(&root, "sub/file.txt", "x");
    let rules = rules_for(&root, "sub/file.txt");
    assert_eq!(rules.indent_style, None);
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
fn a_missing_file_inside_the_project_still_gets_its_rules() {
    let root = temp_folder("editorconfig-missing");
    write(&root, ".editorconfig", "[*.rs]\nindent_size = 4\n");
    assert_eq!(rules_for(&root, "new.rs").indent_size, Some(4));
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
