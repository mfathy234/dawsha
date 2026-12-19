use dawsha_core::dirty::DirtyRows;

#[test]
fn starts_clean() {
    let mut d = DirtyRows::new(5);
    assert!(d.is_clean());
    assert_eq!(d.take(), Vec::<usize>::new());
}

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
fn marks_outside_the_screen_are_ignored() {
    let mut d = DirtyRows::new(3);
    d.mark(3);
    d.mark(100);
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

#[test]
fn mark_all_and_resize() {
    let mut d = DirtyRows::new(3);
    d.mark_all();
    assert_eq!(d.take(), vec![0, 1, 2]);
    d.mark(1);
    d.resize(5);
    assert_eq!(d.rows(), 5);
    assert_eq!(d.take(), vec![0, 1, 2, 3, 4]);
    d.mark(4);
    d.resize(2);
    assert_eq!(d.take(), vec![0, 1]);
}
