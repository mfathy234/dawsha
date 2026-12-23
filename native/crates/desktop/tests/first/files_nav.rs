//! Files navigation diagnostic state behavior.

#[test]
fn navigation_finds_unicode_identifiers_and_checks_project_paths() {
    use dawsha_desktop::app::files::nav::{identifier_at, project_relative, safe_hit};
    use dawsha_lsp::nav_extras::ServerLocation;

    let text = "const قيمة = 1;";
    let start = text.find("قيمة").unwrap_or(0);
    assert_eq!(
        identifier_at(text, start + 2),
        Some(("قيمة".to_string(), 1, 7))
    );
    assert_eq!(identifier_at(text, 0), Some(("const".to_string(), 1, 1)));
    assert_eq!(identifier_at("", 0), None);
    assert_eq!(
        identifier_at("\u{1f642} name", 3),
        Some(("name".to_string(), 1, 4))
    );
    assert_eq!(
        project_relative("C:\\work\\demo", "C:\\work\\demo\\src\\main.rs"),
        Some("src/main.rs".to_string())
    );
    assert_eq!(
        project_relative("C:\\work\\demo", "C:\\work\\other\\main.rs"),
        None
    );
    assert_eq!(
        project_relative(
            "C:\\work\\\u{0645}\u{0634}\u{0631}\u{0648}\u{0639}",
            "C:\\work\\\u{0645}\u{0634}\u{0631}\u{0648}\u{0639}\\src\\main.rs"
        ),
        Some("src/main.rs".to_string())
    );
    let location = ServerLocation {
        file: "C:\\work\\demo\\src\\main.rs".to_string(),
        line: 3,
        column: 2,
        outside: false,
    };
    let hit = safe_hit("C:\\work\\demo", &location);
    assert_eq!(
        hit.map(|value| (value.path, value.line, value.column)),
        Some(("src/main.rs".to_string(), 3, 2))
    );
    let outside = ServerLocation {
        outside: true,
        ..location
    };
    assert!(safe_hit("C:\\work\\demo", &outside).is_none());
}

#[test]
fn rename_preview_applies_fake_server_edits_with_unicode_and_refuses_missing_files() {
    use dawsha_desktop::app::files::nav_rename::{edited_text, preview_files};
    use dawsha_lsp::nav_extras::{ServerFileEdits, TextEdit};

    let edit = TextEdit {
        line: 1,
        column: 7,
        end_line: 1,
        end_column: 11,
        new_text: "قيمة_جديدة".to_string(),
    };
    assert_eq!(
        edited_text("const قيمة;", std::slice::from_ref(&edit))
            .ok()
            .as_deref(),
        Some("const قيمة_جديدة;")
    );
    let utf16_edit = TextEdit {
        line: 1,
        column: 10,
        end_line: 1,
        end_column: 14,
        new_text: "word".to_string(),
    };
    assert_eq!(
        edited_text("\u{1f642} const name;", &[utf16_edit])
            .ok()
            .as_deref(),
        Some("\u{1f642} const word;")
    );

    let outside = ServerFileEdits {
        file: "C:\\work\\other\\x.ts".to_string(),
        edits: vec![edit],
    };
    let result = preview_files("C:\\work\\demo", &[outside], |_| {
        Ok("const قيمة;".to_string())
    });
    assert!(result.is_err());

    let missing = ServerFileEdits {
        file: "C:\\work\\demo\\src\\missing.ts".to_string(),
        edits: Vec::new(),
    };
    let result = preview_files("C:\\work\\demo", &[missing], |_| {
        Err("missing file".to_string())
    });
    assert!(result.is_err());
}
