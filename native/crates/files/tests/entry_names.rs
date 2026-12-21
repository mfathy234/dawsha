mod common;

use dawsha_files::{entry_name_error, join_path, move_error, name_of, parent_of};

#[test]
fn accepts_ordinary_and_arabic_names() {
    assert_eq!(entry_name_error("notes.md", &[], None), None);
    assert_eq!(entry_name_error("ملف.txt", &[], None), None);
}

#[test]
fn refuses_empty_dot_and_reserved_names() {
    assert_eq!(
        entry_name_error("", &[], None).as_deref(),
        Some("Enter a name.")
    );
    assert_eq!(
        entry_name_error(".", &[], None).as_deref(),
        Some("That name is not allowed.")
    );
    assert_eq!(
        entry_name_error("..", &[], None).as_deref(),
        Some("That name is not allowed.")
    );
    assert_eq!(
        entry_name_error(".git", &[], None).as_deref(),
        Some("That name is reserved.")
    );
    assert_eq!(
        entry_name_error(".GIT", &[], None).as_deref(),
        Some("That name is reserved.")
    );
}

#[test]
fn refuses_forbidden_characters_and_control_characters() {
    assert!(entry_name_error("a/b", &[], None).is_some());
    assert!(entry_name_error("a\\b", &[], None).is_some());
    assert!(entry_name_error("a:b", &[], None).is_some());
    assert!(entry_name_error("a*b", &[], None).is_some());
    assert!(entry_name_error("a\u{1}b", &[], None).is_some());
}

#[test]
fn refuses_trailing_dot_or_space_and_leading_space() {
    assert_eq!(
        entry_name_error("name.", &[], None).as_deref(),
        Some("A name cannot end with a dot or a space.")
    );
    assert_eq!(
        entry_name_error("name ", &[], None).as_deref(),
        Some("A name cannot end with a dot or a space.")
    );
    assert_eq!(
        entry_name_error(" name", &[], None).as_deref(),
        Some("A name cannot start with a space.")
    );
}

#[test]
fn refuses_windows_device_names_with_or_without_extension() {
    assert_eq!(
        entry_name_error("CON", &[], None).as_deref(),
        Some("CON is a reserved name on Windows.")
    );
    assert_eq!(
        entry_name_error("lpt1.txt", &[], None).as_deref(),
        Some("lpt1 is a reserved name on Windows.")
    );
    assert_eq!(
        entry_name_error("com9", &[], None).as_deref(),
        Some("com9 is a reserved name on Windows.")
    );
    assert_eq!(entry_name_error("com0", &[], None), None);
    assert_eq!(entry_name_error("console.md", &[], None), None);
}

#[test]
fn refuses_too_long_names_by_utf16_units() {
    let long = "a".repeat(255);
    assert_eq!(entry_name_error(&long, &[], None), None);
    let longer = "a".repeat(256);
    assert_eq!(
        entry_name_error(&longer, &[], None).as_deref(),
        Some("That name is too long.")
    );
}

#[test]
fn clashes_with_siblings_case_insensitively_but_not_with_itself() {
    let siblings = vec!["Readme.md".to_string()];
    assert_eq!(
        entry_name_error("readme.MD", &siblings, None).as_deref(),
        Some("readme.MD already exists here.")
    );
    assert_eq!(
        entry_name_error("Readme.md", &siblings, Some("Readme.md")),
        None
    );
}

#[test]
fn splits_project_paths() {
    assert_eq!(parent_of("src/app/main.ts"), "src/app");
    assert_eq!(parent_of("main.ts"), "");
    assert_eq!(name_of("src/app/main.ts"), "main.ts");
    assert_eq!(name_of("main.ts"), "main.ts");
    assert_eq!(join_path("", "a.txt"), "a.txt");
    assert_eq!(join_path("src", "a.txt"), "src/a.txt");
}

#[test]
fn move_refusals_match_the_explorer() {
    assert_eq!(
        move_error("a.txt", "a.txt", false).as_deref(),
        Some("It is already there.")
    );
    assert_eq!(
        move_error("docs", "docs/inner", true).as_deref(),
        Some("A folder cannot be moved into itself.")
    );
    assert_eq!(move_error("docs", "docs2/inner", true), None);
    assert!(move_error("a.txt", "bad:name.txt", false).is_some());
}
