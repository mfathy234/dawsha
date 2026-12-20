use dawsha_core::diff::diff_rows;

fn s(v: &[&str]) -> Vec<String> {
    v.iter().map(|x| x.to_string()).collect()
}

#[test]
fn identical_screens_have_no_changes() {
    assert_eq!(diff_rows(&s(&["a", "b"]), &s(&["a", "b"])), vec![]);
}

#[test]
fn reports_changed_rows_in_order() {
    assert_eq!(
        diff_rows(&s(&["a", "b", "c"]), &s(&["a", "x", "y"])),
        vec![(1, "x".to_string()), (2, "y".to_string())]
    );
}

#[test]
fn a_longer_new_screen_reports_the_added_rows() {
    assert_eq!(
        diff_rows(&s(&["a"]), &s(&["a", "b"])),
        vec![(1, "b".to_string())]
    );
}

#[test]
fn a_shorter_new_screen_blanks_the_removed_rows() {
    assert_eq!(
        diff_rows(&s(&["a", "b", "c"]), &s(&["a"])),
        vec![(1, String::new()), (2, String::new())]
    );
}

#[test]
fn missing_and_empty_rows_are_equal() {
    assert_eq!(diff_rows(&s(&["a", ""]), &s(&["a"])), vec![]);
}

#[test]
fn rows_beyond_u16_are_ignored() {
    let old = vec![String::new(); 70_000];
    let mut new = old.clone();
    new[69_999] = "x".into();
    new[3] = "y".into();
    assert_eq!(diff_rows(&old, &new), vec![(3, "y".to_string())]);
}

#[test]
fn a_style_change_alone_marks_the_row_changed() {
    use dawsha_core::diff::diff_styled;
    use dawsha_core::style::{Color, Look, Run};
    let run = Run {
        len: 2,
        look: Look {
            fg: Color::Indexed(1),
            ..Look::default()
        },
    };
    let lines = vec!["ab".to_string(), "cd".to_string()];
    let before = vec![vec![], vec![]];
    let after = vec![vec![run], vec![]];
    let (rows, styles) = diff_styled((&lines, &before), (&lines, &after));
    assert_eq!(rows, vec![(0, "ab".to_string())]);
    assert_eq!(styles, vec![vec![run]]);
    let (rows, _) = diff_styled((&lines, &after), (&lines, &after));
    assert!(rows.is_empty());
}
