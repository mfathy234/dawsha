use dawsha_desktop::app::files::nav::{diagnostics_from_values, status_label};
use dawsha_lsp::types::ServerState;
use serde_json::json;

#[test]
fn navigation_status_uses_the_files_labels() {
    assert_eq!(status_label(None), "");
    assert_eq!(status_label(Some(ServerState::Idle)), "");
    assert_eq!(status_label(Some(ServerState::Ready)), "Ready");
    assert_eq!(
        status_label(Some(ServerState::Missing)),
        "No language server"
    );
    assert_eq!(status_label(Some(ServerState::Loading)), "Loading");
    assert_eq!(status_label(Some(ServerState::Error)), "Stopped");
}

#[test]
fn diagnostics_keep_arabic_text_and_windows_project_paths() {
    let diagnostics = diagnostics_from_values(
        "src\\ملف.ts",
        &[
            json!({ "range": { "start": { "line": 2 } }, "severity": 1, "message": "خطأ" }),
            json!({ "range": { "start": { "line": 0 } }, "severity": 2, "message": "warning" }),
            json!({ "message": "malformed" }),
        ],
    );
    assert_eq!(diagnostics.len(), 2);
    assert_eq!(diagnostics[0].path, "src/ملف.ts");
    assert_eq!(diagnostics[0].line, 3);
    assert_eq!(diagnostics[0].message, "خطأ");
    assert_eq!(diagnostics[1].line, 1);
}
