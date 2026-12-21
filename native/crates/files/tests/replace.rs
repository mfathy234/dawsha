mod common;

use common::{temp_folder, write};
use dawsha_files::{line_edits, matcher_for, replace_preview, SearchRequest};
use std::fs;

fn request(query: &str, regex: bool) -> SearchRequest {
    SearchRequest {
        query: query.to_string(),
        match_case: true,
        whole_word: false,
        regex,
        include: String::new(),
    }
}

#[test]
fn regex_replacements_expand_capture_groups() {
    let matcher = matcher_for(&request(r"(\w+)@(\w+)", true)).expect("matcher");
    let edits = line_edits("mail bob@site now", &matcher, "$2 at $1", true, 10).expect("edits");
    assert_eq!(edits.len(), 1);
    assert_eq!(edits[0].new_text, "site at bob");
    assert_eq!(
        (
            edits[0].line,
            edits[0].column,
            edits[0].end_line,
            edits[0].end_column
        ),
        (1, 6, 1, 14)
    );
}

#[test]
fn literal_replacements_keep_dollar_signs() {
    let matcher = matcher_for(&request("price", false)).expect("matcher");
    let edits = line_edits("price here", &matcher, "$1 only", false, 10).expect("edits");
    assert_eq!(edits[0].new_text, "$1 only");
}

#[test]
fn columns_count_utf16_units_so_arabic_lines_line_up_with_the_editor() {
    let matcher = matcher_for(&request("foo", false)).expect("matcher");
    let edits = line_edits("مرحبا foo", &matcher, "bar", false, 10).expect("edits");
    assert_eq!(edits[0].column, 7);
    assert_eq!(edits[0].end_column, 10);
}

#[test]
fn named_groups_and_whole_match_tokens_expand() {
    let matcher = matcher_for(&request(r"(?P<word>cat)", true)).expect("matcher");
    let edits = line_edits("a cat", &matcher, "[$<word>|$&|$`|$']", true, 10).expect("edits");
    assert_eq!(edits[0].new_text, "[cat|cat|a |]");
}

#[test]
fn refuses_when_there_are_too_many_matches() {
    let matcher = matcher_for(&request("x", false)).expect("matcher");
    let refused = line_edits("x x x", &matcher, "y", false, 2);
    assert_eq!(
        refused,
        Err("Too many replacement matches. Narrow the search.".to_string())
    );
}

#[test]
fn preview_lists_edits_per_file_and_writes_nothing() {
    let root = temp_folder("replace-preview");
    write(&root, "a.txt", "old value\nold again\n");
    write(&root, "b.txt", "nothing here\n");
    write(&root, "sub/c.txt", "old\n");
    let folder = root.to_string_lossy().into_owned();
    let preview = replace_preview(&folder, request("old", false), "new").expect("preview");
    let paths: Vec<&str> = preview
        .files
        .iter()
        .map(|file| file.path.as_str())
        .collect();
    assert_eq!(paths, vec!["a.txt", "sub/c.txt"]);
    assert_eq!(preview.files[0].edits.len(), 2);
    assert_eq!(preview.files[0].original, "old value\nold again\n");
    assert!(!preview.truncated);
    assert_eq!(
        fs::read_to_string(root.join("a.txt")).expect("read"),
        "old value\nold again\n"
    );
}

#[test]
fn preview_rejects_an_invalid_replacement_request() {
    let root = temp_folder("replace-invalid");
    let folder = root.to_string_lossy().into_owned();
    let huge = "r".repeat(1024 * 1024 + 1);
    assert_eq!(
        replace_preview(&folder, request("x", false), &huge).err(),
        Some("Invalid replacement.".to_string())
    );
    assert!(replace_preview(&folder, request("(", true), "y").is_err());
}
