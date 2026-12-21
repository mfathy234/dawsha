use dawsha_editor::bidi::{caret_cell, column_at_cell, has_rtl, selection_cells, visual_order};
use dawsha_editor::{find_all, next_match, replace_all, Buffer, FindError, FindOptions};

fn plain() -> FindOptions {
    FindOptions::default()
}

#[test]
fn plain_search_ignores_case_unless_asked() {
    let buffer = Buffer::new("Foo foo food");
    assert_eq!(
        find_all(&buffer, "foo", plain()),
        Ok(vec![0..3, 4..7, 8..11])
    );
    let exact = FindOptions {
        case_sensitive: true,
        ..plain()
    };
    assert_eq!(find_all(&buffer, "foo", exact), Ok(vec![4..7, 8..11]));
}

#[test]
fn whole_word_skips_matches_inside_longer_words() {
    let buffer = Buffer::new("Foo foo food");
    let whole = FindOptions {
        whole_word: true,
        ..plain()
    };
    assert_eq!(find_all(&buffer, "foo", whole), Ok(vec![0..3, 4..7]));
}

#[test]
fn plain_queries_are_not_regular_expressions() {
    let buffer = Buffer::new("a.b axb");
    assert_eq!(find_all(&buffer, "a.b", plain()), Ok(single(0..3)));
}

#[test]
fn regex_mode_supports_lookaround() {
    let buffer = Buffer::new("a foo foo");
    let regex = FindOptions {
        regex: true,
        ..plain()
    };
    assert_eq!(find_all(&buffer, "(?<= )foo", regex), Ok(vec![2..5, 6..9]));
    assert_eq!(find_all(&buffer, "foo(?= foo)", regex), Ok(single(2..5)));
}

#[test]
fn an_invalid_pattern_is_reported_as_a_sentence() {
    let buffer = Buffer::new("x");
    let regex = FindOptions {
        regex: true,
        ..plain()
    };
    let error = find_all(&buffer, "(", regex).expect_err("unbalanced group should fail");
    assert!(matches!(error, FindError::InvalidPattern(_)));
    assert!(error
        .to_string()
        .starts_with("The search pattern is not valid"));
}

#[test]
fn empty_queries_and_empty_matches_find_nothing() {
    let buffer = Buffer::new("abc");
    assert_eq!(find_all(&buffer, "", plain()), Ok(vec![]));
    let regex = FindOptions {
        regex: true,
        ..plain()
    };
    assert_eq!(find_all(&buffer, "x*", regex), Ok(vec![]));
}

#[test]
fn matches_are_character_offsets_even_after_emoji_and_arabic() {
    let buffer = Buffer::new("😀x😀 قال مرحبا");
    assert_eq!(find_all(&buffer, "x", plain()), Ok(single(1..2)));
    assert_eq!(find_all(&buffer, "مرحبا", plain()), Ok(single(8..13)));
}

#[test]
fn next_match_wraps_around_the_end() {
    let matches = vec![1..2, 5..6];
    assert_eq!(next_match(&matches, 0), Some(1..2));
    assert_eq!(next_match(&matches, 2), Some(5..6));
    assert_eq!(next_match(&matches, 6), Some(1..2));
    assert_eq!(next_match(&[], 0), None);
}

#[test]
fn plain_replace_inserts_the_text_literally() {
    let buffer = Buffer::new("a a");
    let changes = replace_all(&buffer, "a", "$1", plain()).expect("replace");
    let mut edited = buffer.clone();
    edited.apply(&changes).expect("apply");
    assert_eq!(edited.text(), "$1 $1");
}

#[test]
fn regex_replace_expands_groups() {
    let buffer = Buffer::new("ab@x cd@x");
    let regex = FindOptions {
        regex: true,
        ..plain()
    };
    let changes = replace_all(&buffer, r"(\w+)@x", "$1@y", regex).expect("replace");
    let mut edited = buffer.clone();
    edited.apply(&changes).expect("apply");
    assert_eq!(edited.text(), "ab@y cd@y");
}

#[test]
fn ltr_lines_keep_their_order_and_carets_step_one_cell_each() {
    assert_eq!(visual_order("abc"), vec![0, 1, 2]);
    assert!(!has_rtl("abc"));
    for column in 0..=3 {
        assert_eq!(caret_cell("abc", column), column);
    }
}

#[test]
fn an_arabic_word_reads_right_to_left() {
    let line = "مرح";
    assert!(has_rtl(line));
    assert_eq!(visual_order(line), vec![2, 1, 0]);
    assert_eq!(
        caret_cell(line, 0),
        3,
        "the start of an Arabic line sits at its right edge"
    );
    assert_eq!(caret_cell(line, 3), 0, "its end sits at the left edge");
    assert_eq!(column_at_cell(line, 3), 0);
}

#[test]
fn mixed_lines_keep_the_latin_run_and_reverse_the_arabic_run() {
    let line = "abc مرح";
    assert_eq!(visual_order(line), vec![0, 1, 2, 3, 6, 5, 4]);
    assert_eq!(selection_cells(line, 4, 7), vec![4..7]);
    assert_eq!(selection_cells(line, 4, 5), vec![6..7]);
}

#[test]
fn a_selection_over_arabic_paints_cells_in_visual_runs() {
    assert_eq!(selection_cells("مرح", 0, 3), vec![0..3]);
    assert_eq!(selection_cells("abc", 1, 2), vec![1..2]);
    assert!(selection_cells("abc", 2, 2).is_empty());
}

#[test]
fn the_match_count_is_what_the_widget_shows() {
    let buffer = Buffer::new("Foo foo food");
    assert_eq!(dawsha_editor::count_matches(&buffer, "foo", plain()), Ok(3));
    assert_eq!(dawsha_editor::count_matches(&buffer, "zzz", plain()), Ok(0));
}

fn single(range: std::ops::Range<usize>) -> Vec<std::ops::Range<usize>> {
    std::iter::once(range).collect()
}
