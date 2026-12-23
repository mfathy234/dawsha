use dawsha_desktop::selection::{Point, Selection};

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
fn rows_flow_like_text_and_trailing_spaces_are_dropped() {
    let s = Selection::new(p(0, 6)).extended(p(2, 5));
    assert_eq!(s.text(&lines()), "world\nsecond line\n");
    assert!(s.contains(p(1, 0)) && s.contains(p(1, 50)));
    assert!(!s.contains(p(0, 5)) && !s.contains(p(3, 0)));

    let past_the_line = Selection::new(p(1, 7)).extended(p(1, 99));
    assert_eq!(past_the_line.text(&lines()), "line");
    let past_the_screen = Selection::new(p(3, 0)).extended(p(9, 9));
    assert_eq!(past_the_screen.text(&lines()), "مرحبا بالعالم");
}
