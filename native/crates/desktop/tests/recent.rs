use dawsha_desktop::recent::{clean, label, push, remove, same};

fn v(items: &[&str]) -> Vec<String> {
    items.iter().map(|s| s.to_string()).collect()
}

#[test]
fn paths_are_cleaned() {
    assert_eq!(
        clean("  \"C:/Work/dawsha/\"  ").as_deref(),
        Some("C:\\Work\\dawsha")
    );
    assert_eq!(clean("C:\\Work\\\\").as_deref(), Some("C:\\Work"));
    assert_eq!(clean("C:\\").as_deref(), Some("C:\\"));
    assert_eq!(clean("C:").as_deref(), Some("C:\\"));
    assert_eq!(clean("d:/").as_deref(), Some("d:\\"));
    assert_eq!(clean("   "), None);
    assert_eq!(clean("\"\""), None);
}

#[test]
fn spellings_of_one_folder_are_the_same() {
    assert!(same("C:\\Work\\Dawsha", "c:/work/dawsha/"));
    assert!(same("C:\\Users\\Ünal", "c:\\users\\ünal"));
    assert!(!same("C:\\Work\\dawsha", "C:\\Work\\dawsha2"));
    assert!(!same("", ""));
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

#[test]
fn folders_can_be_forgotten() {
    let list = v(&["C:\\a", "C:\\B", "C:\\c"]);
    assert_eq!(remove(&list, "c:/b"), v(&["C:\\a", "C:\\c"]));
    assert_eq!(remove(&list, "C:\\zz"), list);
}

#[test]
fn labels_are_the_last_folder_name() {
    assert_eq!(label("C:\\Work\\dawsha\\"), "dawsha");
    assert_eq!(label("C:/"), "C:");
    assert_eq!(label("relative"), "relative");
    assert_eq!(label(""), "");
}
