//! Files navigation diagnostic state behavior.

use dawsha_desktop::files_ui::{diagnostics_counts, Diagnostic, DiagnosticSeverity, FilesState};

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
