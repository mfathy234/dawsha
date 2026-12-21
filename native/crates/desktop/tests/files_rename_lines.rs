use dawsha_desktop::app::files::nav_rename::changed_lines;

#[test]
fn rename_preview_pairs_each_changed_line_before_and_after() {
    let changes = changed_lines(
        "fn main() {\n    old();\n}\n",
        "fn main() {\n    new();\n}\n",
    );

    assert_eq!(changes.len(), 1);
    assert_eq!(changes[0].before.as_deref(), Some("    old();"));
    assert_eq!(changes[0].after.as_deref(), Some("    new();"));
}

#[test]
fn rename_preview_reports_added_and_removed_lines_and_arabic_text() {
    let changes = changed_lines(
        "fn main() {\n    // قديم\n}\n",
        "fn main() {\n    // جديد\n    run();\n}\n",
    );

    assert_eq!(changes.len(), 2);
    assert_eq!(changes[0].before.as_deref(), Some("    // قديم"));
    assert_eq!(changes[0].after.as_deref(), Some("    // جديد"));
    assert_eq!(changes[1].before, None);
    assert_eq!(changes[1].after.as_deref(), Some("    run();"));
}
