use dawsha_core::scrollback::Scrollback;

#[test]
fn keeps_lines_in_order() {
    let mut s = Scrollback::new(100);
    s.push("one".into());
    s.push("two".into());
    assert_eq!(s.lines().collect::<Vec<_>>(), ["one", "two"]);
    assert_eq!(s.len(), 2);
    assert_eq!(s.bytes(), 6);
}

#[test]
fn evicts_oldest_lines_when_over_the_byte_cap() {
    let mut s = Scrollback::new(10);
    s.push("aaaa".into());
    s.push("bbbb".into());
    s.push("cccc".into());
    assert_eq!(s.lines().collect::<Vec<_>>(), ["bbbb", "cccc"]);
    assert_eq!(s.bytes(), 8);
    assert_eq!(s.evicted(), 1);
}

#[test]
fn counts_utf8_bytes_not_chars() {
    let mut s = Scrollback::new(100);
    s.push("مرحبا".into());
    assert_eq!(s.bytes(), "مرحبا".len());
}

#[test]
fn a_single_line_larger_than_the_cap_is_kept_alone() {
    let mut s = Scrollback::new(4);
    s.push("ab".into());
    s.push("0123456789".into());
    assert_eq!(s.lines().collect::<Vec<_>>(), ["0123456789"]);
    assert_eq!(s.evicted(), 1);
}

#[test]
fn clear_resets_everything_but_the_cap() {
    let mut s = Scrollback::new(10);
    s.push("abc".into());
    s.clear();
    assert_eq!((s.len(), s.bytes()), (0, 0));
    assert!(s.is_empty());
    assert_eq!(s.cap(), 10);
}

#[test]
fn get_reads_by_index_from_oldest() {
    let mut s = Scrollback::new(100);
    s.push("x".into());
    s.push("y".into());
    assert_eq!(s.get(0), Some("x"));
    assert_eq!(s.get(1), Some("y"));
    assert_eq!(s.get(2), None);
}
