use dawsha_editor::bidi::{selection_cells, visual_order};
use dawsha_editor::{find_all, replace_all, Buffer, FindError, FindOptions};

fn plain() -> FindOptions {
    FindOptions::default()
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
fn mixed_lines_keep_the_latin_run_and_reverse_the_arabic_run() {
    let line = "abc مرح";
    assert_eq!(visual_order(line), vec![0, 1, 2, 3, 6, 5, 4]);
    assert_eq!(selection_cells(line, 4, 7), vec![4..7]);
    assert_eq!(selection_cells(line, 4, 5), vec![6..7]);
}

fn single(range: std::ops::Range<usize>) -> Vec<std::ops::Range<usize>> {
    std::iter::once(range).collect()
}
