//! Tests for the shared transcript helpers: text cleanup, timestamps, Codex tool calls, and Codex output reading.

use dawsha_timeline::transcript::{clean_text, flat, strip_ansi};

#[test]
fn flat_counts_arabic_text_by_characters_without_splitting_one() {
    assert_eq!(flat("مرحبا بالعالم", 5), "مرحب…");
}

#[test]
fn strip_ansi_removes_colour_codes_and_keeps_line_breaks_as_lf() {
    assert_eq!(strip_ansi("\u{1b}[31mred\u{1b}[0m\r\nnext"), "red\nnext");
    assert_eq!(clean_text("plain \u{9b} text"), "plain  text");
}
