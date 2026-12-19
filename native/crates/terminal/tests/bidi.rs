//! Matches Electron Dawsha's handling of Claude Code's visual-order Arabic (recorded from
//! src/shared/visualOrder.ts into tests/fixtures/bidi/visual-order.json).
use dawsha_terminal::bidi::{has_arabic, logical_from_visual, visual_from_logical};
use serde_json::Value;
use std::path::PathBuf;

fn cases() -> Vec<Value> {
    let path = PathBuf::from(env!("CARGO_MANIFEST_DIR"))
        .join("../../../tests/fixtures/bidi/visual-order.json");
    serde_json::from_str::<Value>(&std::fs::read_to_string(path).expect("fixture")).expect("json")
        ["cases"]
        .as_array()
        .cloned()
        .unwrap_or_default()
}

fn s(v: &Value, k: &str) -> String {
    v[k].as_str().unwrap_or_default().to_string()
}

#[test]
fn visual_lines_come_back_in_reading_order() {
    let all = cases();
    assert!(all.len() >= 15);
    for c in &all {
        assert_eq!(
            logical_from_visual(&s(c, "visual")),
            s(c, "logical"),
            "visual {:?}",
            s(c, "visual")
        );
    }
}

#[test]
fn reading_order_becomes_the_visual_order_claude_prints() {
    for c in cases().iter().filter(|c| c["from"] == "logical") {
        assert_eq!(
            visual_from_logical(&s(c, "input")),
            s(c, "visual"),
            "input {:?}",
            s(c, "input")
        );
    }
}

#[test]
fn lines_without_arabic_are_untouched() {
    for line in ["", "plain text 123", "● Bash(npm test)", "│ box │"] {
        assert!(!has_arabic(line));
        assert_eq!(logical_from_visual(line), line);
        assert_eq!(visual_from_logical(line), line);
    }
}

#[test]
fn gutter_only_lines_are_untouched() {
    assert_eq!(logical_from_visual("  ● "), "  ● ");
}

#[test]
fn combining_marks_stay_on_their_letter() {
    let logical = "شغّل";
    let visual = visual_from_logical(logical);
    assert_eq!(visual.chars().count(), logical.chars().count());
    assert_eq!(logical_from_visual(&visual), logical);
}
