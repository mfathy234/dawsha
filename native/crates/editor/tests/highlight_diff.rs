use dawsha_editor::diff::{inline_diff, side_by_side, LineChange};
use dawsha_editor::language::{language_for_path, Language};
use dawsha_editor::SyntaxHighlighter;

fn lines(text: &str) -> Vec<String> {
    text.split('\n').map(str::to_string).collect()
}

#[test]
fn common_languages_get_coloured_spans() {
    let samples = [
        (Language::TypeScript, "const x: number = 1;"),
        (Language::JavaScript, "const x = 1;"),
        (Language::CSharp, "public class A { int x = 1; }"),
        (Language::Python, "def f(x):"),
        (Language::Json, "{\"a\": 1}"),
        (Language::Markdown, "# Title"),
        (Language::Css, "a { color: red; }"),
        (Language::Html, "<div class=\"x\">"),
        (Language::Sql, "SELECT * FROM t;"),
        (Language::Yaml, "key: value"),
        (Language::Rust, "fn main() {}"),
    ];
    for (language, sample) in samples {
        let mut highlighter = SyntaxHighlighter::new(language, true);
        highlighter.update(&lines(sample), 0);
        assert!(
            highlighter.spans(0).len() > 1,
            "{language:?} should split {sample:?} into styled runs"
        );
        let covered = highlighter
            .spans(0)
            .last()
            .map(|span| span.end)
            .unwrap_or(0);
        assert_eq!(
            covered,
            sample.chars().count(),
            "{language:?} spans should cover the line"
        );
    }
}

#[test]
fn plain_text_is_one_run_or_none() {
    let mut highlighter = SyntaxHighlighter::new(Language::Plain, false);
    highlighter.update(&lines("just words"), 0);
    assert!(highlighter.spans(0).len() <= 1);
    assert!(highlighter.spans(7).is_empty());
}

#[test]
fn spans_count_arabic_and_emoji_as_characters() {
    let mut highlighter = SyntaxHighlighter::new(Language::JavaScript, false);
    let sample = "const s = '😀مرحبا';";
    highlighter.update(&lines(sample), 0);
    assert_eq!(
        highlighter.spans(0).last().map(|span| span.end),
        Some(sample.chars().count())
    );
}

#[test]
fn an_incremental_update_matches_a_full_one() {
    let before = lines("let a = 1;\nlet b = `open\nx\nend`;\nlet c = 3;");
    let after = lines("let a = 1;\nlet b = 'open\nx\nend';\nlet c = 3;");
    let mut incremental = SyntaxHighlighter::new(Language::JavaScript, true);
    incremental.update(&before, 0);
    incremental.update(&after, 1);
    let mut full = SyntaxHighlighter::new(Language::JavaScript, true);
    full.update(&after, 0);
    for index in 0..after.len() {
        assert_eq!(
            incremental.spans(index),
            full.spans(index),
            "line {index} should match a full pass"
        );
    }
}

#[test]
fn an_open_string_colours_the_lines_inside_it() {
    let mut open = SyntaxHighlighter::new(Language::JavaScript, true);
    open.update(&lines("let a = `open\nstill open\nend`;"), 0);
    let mut alone = SyntaxHighlighter::new(Language::JavaScript, true);
    alone.update(&lines("still open"), 0);
    assert_ne!(open.spans(1), alone.spans(0));
}

#[test]
fn the_languages_resolve_from_file_names() {
    assert_ne!(language_for_path("a.ts"), Language::Plain);
    assert_ne!(language_for_path("a.cs"), Language::Plain);
    assert_eq!(language_for_path("a.txt"), Language::Plain);
}

#[test]
fn side_by_side_pairs_changed_lines_and_keeps_additions_apart() {
    let rows = side_by_side("a\nb\nc", "a\nB\nc\nd");
    let kinds: Vec<LineChange> = rows.iter().map(|row| row.change).collect();
    assert_eq!(
        kinds,
        vec![
            LineChange::Same,
            LineChange::Changed,
            LineChange::Same,
            LineChange::Added
        ]
    );
    assert_eq!(rows[1].left, Some((1, "b".to_string())));
    assert_eq!(rows[1].right, Some((1, "B".to_string())));
    assert_eq!(rows[3].left, None);
    assert_eq!(rows[3].right, Some((3, "d".to_string())));
}

#[test]
fn side_by_side_marks_removed_lines_with_nothing_on_the_right() {
    let rows = side_by_side("a\nb", "a");
    assert_eq!(rows.last().map(|row| row.change), Some(LineChange::Removed));
    assert_eq!(rows.last().and_then(|row| row.right.clone()), None);
}

#[test]
fn inline_diff_lists_removed_then_added_lines_in_place() {
    let lines = inline_diff("one\ntwo\nthree", "one\n2\nthree");
    let summary: Vec<(LineChange, &str)> = lines
        .iter()
        .map(|line| (line.change, line.text.as_str()))
        .collect();
    assert_eq!(
        summary,
        vec![
            (LineChange::Same, "one"),
            (LineChange::Removed, "two"),
            (LineChange::Added, "2"),
            (LineChange::Same, "three")
        ]
    );
    assert_eq!(lines[3].base_index, Some(2));
    assert_eq!(lines[3].other_index, Some(2));
}

#[test]
fn arabic_lines_diff_like_any_other() {
    let rows = side_by_side("مرحبا\nعالم", "مرحبا\nدنيا");
    assert_eq!(rows[1].change, LineChange::Changed);
    assert_eq!(rows[1].right, Some((1, "دنيا".to_string())));
}
