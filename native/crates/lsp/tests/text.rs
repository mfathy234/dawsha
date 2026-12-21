use dawsha_lsp::text::{apply_content_changes, file_path_from_uri, normalize_uri, root_uri};
use dawsha_lsp::types::{ContentChange, Position, Range};
use std::path::Path;

fn pos(line: usize, character: usize) -> Position {
    Position { line, character }
}

fn replace(start: Position, end: Position, text: &str) -> ContentChange {
    ContentChange {
        range: Some(Range { start, end }),
        text: text.to_string(),
    }
}

#[test]
fn a_single_line_change_replaces_only_its_range() {
    let out = apply_content_changes("const a = 1;\n", &[replace(pos(0, 10), pos(0, 11), "2")]);
    assert_eq!(out, "const a = 2;\n");
}

#[test]
fn changes_apply_in_order_across_crlf_lines() {
    let text = "one\r\ntwo\r\nthree";
    let changes = [
        replace(pos(1, 0), pos(1, 3), "2"),
        replace(pos(2, 5), pos(2, 5), "!"),
    ];
    assert_eq!(apply_content_changes(text, &changes), "one\r\n2\r\nthree!");
}

#[test]
fn characters_count_utf16_units_so_an_emoji_takes_two() {
    let text = "a😀b\n";
    let out = apply_content_changes(text, &[replace(pos(0, 3), pos(0, 4), "X")]);
    assert_eq!(out, "a😀X\n");
}

#[test]
fn arabic_text_is_addressed_by_its_utf16_position() {
    let text = "سلام عالم\nsecond";
    let out = apply_content_changes(text, &[replace(pos(0, 5), pos(0, 9), "دنيا")]);
    assert_eq!(out, "سلام دنيا\nsecond");
}

#[test]
fn a_change_without_a_range_replaces_the_whole_text() {
    let out = apply_content_changes(
        "old",
        &[ContentChange {
            range: None,
            text: "new".to_string(),
        }],
    );
    assert_eq!(out, "new");
}

#[test]
fn a_line_past_the_end_appends_at_the_end() {
    let out = apply_content_changes("x\n", &[replace(pos(9, 0), pos(9, 0), "tail")]);
    assert_eq!(out, "x\ntail");
}

#[test]
fn drive_letter_uri_forms_are_normalised_to_lower_case_colon() {
    assert_eq!(
        normalize_uri("file:///C%3A/work/a.ts"),
        "file:///c:/work/a.ts"
    );
    assert_eq!(
        normalize_uri("FILE:///D:/work/a.ts"),
        "file:///d:/work/a.ts"
    );
    assert_eq!(normalize_uri("file:///home/a.ts"), "file:///home/a.ts");
    assert_eq!(normalize_uri("untitled:Untitled-1"), "untitled:Untitled-1");
}

#[test]
fn root_uri_encodes_spaces_and_arabic_segments() {
    let uri = root_uri(Path::new(r"C:\Users\أحمد\my app"));
    assert_eq!(uri, "file:///C:/Users/%D8%A3%D8%AD%D9%85%D8%AF/my%20app");
}

#[test]
fn file_uri_decodes_back_to_a_path() {
    let path = file_path_from_uri("file:///C%3A/Users/my%20app/a.ts").expect("file uri");
    assert_eq!(path.replace('\\', "/"), "C:/Users/my app/a.ts");
}

#[test]
fn a_bad_escape_or_a_non_file_uri_has_no_path() {
    assert_eq!(file_path_from_uri("file:///C:/bad%zz"), None);
    assert_eq!(file_path_from_uri("https://example.com/a.ts"), None);
}
