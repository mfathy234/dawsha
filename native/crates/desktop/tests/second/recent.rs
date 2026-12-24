use dawsha_desktop::recent::push;

fn v(items: &[&str]) -> Vec<String> {
    items.iter().map(|s| s.to_string()).collect()
}

#[test]
fn the_newest_folder_goes_first_without_duplicates() {
    let list = v(&["C:\\a", "C:\\b", "C:\\c"]);
    assert_eq!(push(&list, "c:/b/", 10), v(&["c:\\b", "C:\\a", "C:\\c"]));
    assert_eq!(push(&list, "C:\\d", 3), v(&["C:\\d", "C:\\a", "C:\\b"]));
    assert_eq!(push(&list, "  ", 2), v(&["C:\\a", "C:\\b"]));
    assert_eq!(push(&list, "C:\\d", 0), Vec::<String>::new());
    assert_eq!(
        list,
        v(&["C:\\a", "C:\\b", "C:\\c"]),
        "the input is not changed"
    );
}
