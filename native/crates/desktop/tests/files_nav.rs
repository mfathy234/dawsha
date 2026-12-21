//! Files navigation diagnostic state behavior.

use dawsha_desktop::files_ui::{diagnostics_counts, Diagnostic, DiagnosticSeverity, FilesState};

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

#[test]
fn diagnostics_replace_per_file_and_count_errors_and_warnings() {
    let mut state = FilesState::default();
    state.set_diagnostics(
        "src/one.ts",
        vec![Diagnostic {
            path: String::new(),
            line: 2,
            severity: DiagnosticSeverity::Error,
            message: "unexpected token".to_string(),
        }],
    );
    state.set_diagnostics(
        "مجلد/two.py",
        vec![Diagnostic {
            path: String::new(),
            line: 4,
            severity: DiagnosticSeverity::Warning,
            message: "check this value".to_string(),
        }],
    );

    assert_eq!(diagnostics_counts(&state.diagnostics), (1, 1));
    assert_eq!(state.diagnostics[1].path, "مجلد/two.py");

    state.set_diagnostics("src/one.ts", Vec::new());
    assert_eq!(diagnostics_counts(&state.diagnostics), (0, 1));
    state.clear_diagnostics("مجلد/two.py");
    assert!(state.diagnostics.is_empty());
}

#[test]
fn diagnostic_counts_ignore_information_and_hints() {
    let diagnostics = [
        Diagnostic {
            path: "a.cs".to_string(),
            line: 1,
            severity: DiagnosticSeverity::Information,
            message: "info".to_string(),
        },
        Diagnostic {
            path: "a.cs".to_string(),
            line: 1,
            severity: DiagnosticSeverity::Hint,
            message: "hint".to_string(),
        },
    ];
    assert_eq!(diagnostics_counts(&diagnostics), (0, 0));
}
