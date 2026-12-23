use dawsha_core::scrollback::Scrollback;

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
fn a_single_line_larger_than_the_cap_is_kept_alone() {
    let mut s = Scrollback::new(4);
    s.push("ab".into());
    s.push("0123456789".into());
    assert_eq!(s.lines().collect::<Vec<_>>(), ["0123456789"]);
    assert_eq!(s.evicted(), 1);
}
