//! The words of the "opened a pane" notice take at most two lines.

use dawsha_desktop::ui::{clamp_lines, Role};

const WIDTH: f32 = 340.0;

#[test]
fn short_words_stay_as_they_are() {
    assert_eq!(
        clamp_lines("Claude opened a pane.", Role::Body, WIDTH, 2),
        "Claude opened a pane."
    );
}

#[test]
fn long_words_end_in_an_ellipsis_after_two_lines() {
    for long in [
        "Claude Code (a very long project name) opened Codex in another long folder name. "
            .repeat(4),
        "فتح كلود نافذة جديدة في مشروع المتجر الإلكتروني الطويل جدا ".repeat(6),
    ] {
        let shown = clamp_lines(&long, Role::Body, WIDTH, 2);
        assert!(shown.ends_with('…'), "{shown}");
        let kept = shown.trim_end_matches('…');
        assert!(long.starts_with(kept));
        assert!(kept.chars().count() > 40, "{shown}");
        assert!(kept.chars().count() < 160, "{shown}");
    }
}
