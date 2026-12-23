//! Ported from tests/unit/recap.test.ts: the per-session recap line read from a terminal screen.

use dawsha_recap::screen_recap::{clean_recap, output_lines, recap_from_screen};

#[test]
fn recap_from_screen_prefers_the_recap_line_claude_printed() {
    let screen =
        "● Edit(a.ts)\n● Done with the sidebar.\n※ recap: Sorting closed sessions; e2e next.\n> ";
    assert_eq!(
        recap_from_screen(screen),
        "Sorting closed sessions; e2e next."
    );
}

#[test]
fn clean_recap_strips_markup_and_control_characters_and_caps_the_length() {
    assert_eq!(
        clean_recap("**Fixed** `x` [docs](http://a.b)\u{1b}[0m"),
        "Fixed x docs [0m"
    );
    assert_eq!(clean_recap(&"a".repeat(500)).chars().count(), 240);
}

#[test]
fn output_lines_keeps_the_output_above_the_input_box_and_drops_borders_and_the_status_line() {
    let screen = [
        "● Ran the audit spec, 12 screenshots saved.",
        "  Waiting for 1 background agent",
        "────────────────────",
        "❯ ",
        "────────────────────",
        "● main  ✻ claude  Opus 5.5",
        "▸▸ bypass permissions on (shift+tab to cycle)",
    ]
    .join("\n");
    assert_eq!(
        output_lines(&screen, 3),
        vec![
            "● Ran the audit spec, 12 screenshots saved.",
            "  Waiting for 1 background agent"
        ]
    );
}
