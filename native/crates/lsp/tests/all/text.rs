use dawsha_lsp::text::{apply_content_changes, file_path_from_uri, root_uri};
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
fn root_uri_encodes_spaces_and_arabic_segments() {
    let uri = root_uri(Path::new(r"C:\Users\أحمد\my app"));
    assert_eq!(uri, "file:///C:/Users/%D8%A3%D8%AD%D9%85%D8%AF/my%20app");
}

#[test]
fn a_bad_escape_or_a_non_file_uri_has_no_path() {
    assert_eq!(file_path_from_uri("file:///C:/bad%zz"), None);
    assert_eq!(file_path_from_uri("https://example.com/a.ts"), None);
}
