//! Ported from tests/unit/recap.test.ts: the per-session recap line read from a terminal screen.

use dawsha_recap::screen_recap::{
    clean_recap, is_recap_line, keep_recap, output_lines, recap_from_screen,
};

#[test]
fn keep_recap_retains_the_last_reply_while_a_tool_runs() {
    assert_eq!(
        keep_recap("Fixed the import.", "● Bash(npm test)"),
        "Fixed the import."
    );
    assert_eq!(keep_recap("", "● Bash(npm test)"), "");
    assert_eq!(keep_recap("Old reply", "recap: New reply"), "New reply");
}

#[test]
fn recap_from_screen_strips_the_optional_recap_configuration_hint() {
    assert_eq!(
        recap_from_screen("recap: Fixed the import (turn off recaps in /config)"),
        "Fixed the import"
    );
    assert_eq!(
        recap_from_screen("recap: Tests next (turn off recap…)"),
        "Tests next"
    );
}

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
fn recap_from_screen_ignores_the_status_line_under_the_input_box_and_remote_control_notices() {
    let screen = [
        "● The trial ran the all-modules package, then moved to the monthly HR package.",
        "● Remote Control disconnected, another connection took over this session (code 4090)",
        "────────────────",
        "❯ ",
        "────────────────",
        "● main  ✻ claude Opus 5.5",
        "  ▸▸ bypass permissions on (shift+tab to cycle)",
    ]
    .join("\n");
    assert_eq!(
        recap_from_screen(&screen),
        "The trial ran the all-modules package, then moved to the monthly HR package."
    );
}

#[test]
fn recap_from_screen_says_nothing_when_only_notices_and_the_status_line_are_there() {
    assert_eq!(
        recap_from_screen("● Remote Control not started\n❯ \n● main  ✻ claude Opus 5.5"),
        ""
    );
}

#[test]
fn recap_from_screen_takes_the_latest_recap() {
    assert_eq!(recap_from_screen("recap: old\nrecap: new"), "new");
}

#[test]
fn recap_from_screen_falls_back_to_the_last_reply_and_skips_tool_calls() {
    let screen = "● I fixed the import.\n● Bash(npm test)\n  ⎿ ok";
    assert_eq!(recap_from_screen(screen), "I fixed the import.");
}

#[test]
fn recap_from_screen_gives_nothing_when_there_is_neither() {
    assert_eq!(recap_from_screen("$ ls\nfile"), "");
    assert_eq!(recap_from_screen(""), "");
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
fn clean_recap_keeps_arabic_text_whole_when_it_is_capped() {
    let arabic = "مراجعة ".repeat(80);
    let capped = clean_recap(&arabic);
    assert_eq!(capped.chars().count(), 240);
    assert!(capped.ends_with('…'));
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

#[test]
fn output_lines_drops_border_rows_joined_into_one_long_line_and_finds_the_input_box_inside_them() {
    let rule = "─".repeat(60);
    let screen = [
        "● Committed the layout, rail and CI changes.".to_string(),
        format!("{rule}{rule}{rule}→"),
        format!("{rule}{rule}"),
        format!("{rule} ❯ "),
        rule.clone(),
        "● main  ✻ claude  Opus 5.5".to_string(),
    ]
    .join("\n");
    assert_eq!(
        output_lines(&screen, 3),
        vec!["● Committed the layout, rail and CI changes."]
    );
}

#[test]
fn output_lines_keeps_the_words_of_a_line_that_a_border_runs_through() {
    assert_eq!(
        output_lines("──── Tests  41 passed ────\n", 3),
        vec!["Tests  41 passed"]
    );
}

#[test]
fn output_lines_uses_the_whole_screen_when_there_is_no_input_box() {
    assert_eq!(
        output_lines("$ npm test\n\nPASS src/a.test.ts\n", 3),
        vec!["$ npm test", "PASS src/a.test.ts"]
    );
}

#[test]
fn is_recap_line_spots_the_recap_line_claude_prints() {
    assert!(is_recap_line("※ recap: Fixed the import."));
    assert!(is_recap_line("  recap: Fixed the import."));
    assert!(!is_recap_line("● Fixed the recap of the import"));
    assert!(!is_recap_line(""));
}
