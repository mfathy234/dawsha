//! Highlighting after an edit equals highlighting from scratch, and a runaway pattern gives up.

use dawsha_editor::{find_bounded, FindOptions, Language, LineHighlighter};

fn lit(lines: &[&str], highlighter: &mut LineHighlighter) {
    highlighter.advance(lines.len(), |at| lines[at].to_string(), || true);
}

#[test]
fn an_edit_relights_as_a_full_pass_would() {
    let before = ["const a = 1", "const b = 2", "const c = 3"];
    let after = ["const a = 1", "/* opened", "const b = 2", "const c = 3"];
    let mut edited = LineHighlighter::new(Language::TypeScript, true, before.len());
    lit(&before, &mut edited);
    edited.splice(1, 0, 1);
    lit(&after, &mut edited);
    let mut full = LineHighlighter::new(Language::TypeScript, true, after.len());
    lit(&after, &mut full);
    for line in 0..after.len() {
        assert_eq!(edited.spans(line), full.spans(line), "line {line}");
    }
}

#[test]
fn a_backtracking_pattern_is_bounded() {
    let buffer = dawsha_editor::Buffer::new(&format!("{}!", "a".repeat(10_000)));
    let options = FindOptions {
        regex: true,
        ..FindOptions::default()
    };
    let found = find_bounded(&buffer, r"(a+)+\1$", options, 100);
    assert!(found.map_or(true, |found| found.len() <= 100));
}
