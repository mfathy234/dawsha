use dawsha_desktop::selection::{word_at, Point, Selection};

fn p(row: usize, col: usize) -> Point {
    Point { row, col }
}

fn lines() -> Vec<String> {
    vec![
        "hello world   ".into(),
        "second line".into(),
        "".into(),
        "مرحبا بالعالم".into(),
    ]
}

#[test]
fn a_click_without_a_drag_selects_nothing() {
    let s = Selection::new(p(0, 3));
    assert!(s.is_empty());
    assert_eq!(s.text(&lines()), "");
    assert!(!s.contains(p(0, 3)));
}

#[test]
fn a_drag_on_one_row_selects_the_columns_between_inclusive() {
    let s = Selection::new(p(0, 0)).extended(p(0, 4));
    assert_eq!(s.text(&lines()), "hello");
    assert!(s.contains(p(0, 0)) && s.contains(p(0, 4)) && !s.contains(p(0, 5)));
}

#[test]
fn dragging_backwards_is_the_same_as_forwards() {
    let a = Selection::new(p(1, 6)).extended(p(0, 6));
    let b = Selection::new(p(0, 6)).extended(p(1, 6));
    assert_eq!(a.ordered(), (p(0, 6), p(1, 6)));
    assert_eq!(a.text(&lines()), b.text(&lines()));
    assert_eq!(
        a.text(&lines()),
        "world\nsecond",
        "every piece loses its trailing spaces"
    );
}

#[test]
fn rows_flow_like_text_and_trailing_spaces_are_dropped() {
    let s = Selection::new(p(0, 6)).extended(p(2, 5));
    assert_eq!(s.text(&lines()), "world\nsecond line\n");
    assert!(s.contains(p(1, 0)) && s.contains(p(1, 50)));
    assert!(!s.contains(p(0, 5)) && !s.contains(p(3, 0)));
}

#[test]
fn columns_past_the_end_of_a_line_are_clamped() {
    let s = Selection::new(p(1, 7)).extended(p(1, 99));
    assert_eq!(s.text(&lines()), "line");
}

#[test]
fn rows_past_the_last_line_are_ignored() {
    let s = Selection::new(p(3, 0)).extended(p(9, 9));
    assert_eq!(s.text(&lines()), "مرحبا بالعالم");
}

#[test]
fn arabic_is_selected_by_character() {
    let s = Selection::new(p(3, 0)).extended(p(3, 4));
    assert_eq!(s.text(&lines()), "مرحبا");
}

#[test]
fn double_click_finds_the_word() {
    assert_eq!(word_at("hello world", 7), Some((6, 10)));
    assert_eq!(word_at("hello world", 0), Some((0, 4)));
    assert_eq!(word_at("hello world", 5), None);
    assert_eq!(word_at("snake_case-name", 2), Some((0, 9)));
    assert_eq!(word_at("مرحبا بالعالم", 8), Some((6, 12)));
    assert_eq!(word_at("abc", 10), None);
}
