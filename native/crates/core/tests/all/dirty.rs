use dawsha_core::dirty::DirtyRows;

#[test]
fn take_returns_sorted_unique_rows_and_clears() {
    let mut d = DirtyRows::new(10);
    d.mark(7);
    d.mark(2);
    d.mark(7);
    assert_eq!(d.take(), vec![2, 7]);
    assert!(d.is_clean());
}

#[test]
fn mark_range_is_half_open_and_clamped() {
    let mut d = DirtyRows::new(5);
    d.mark_range(3, 9);
    assert_eq!(d.take(), vec![3, 4]);
    d.mark_range(2, 2);
    assert!(d.is_clean());
}
