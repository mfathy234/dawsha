use dawsha_core::diff::diff_rows;

fn s(v: &[&str]) -> Vec<String> {
    v.iter().map(|x| x.to_string()).collect()
}

#[test]
fn reports_changed_rows_in_order() {
    assert_eq!(
        diff_rows(&s(&["a", "b", "c"]), &s(&["a", "x", "y"])),
        vec![(1, "x".to_string()), (2, "y".to_string())]
    );
}
