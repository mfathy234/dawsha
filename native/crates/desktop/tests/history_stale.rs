//! Late history results cannot leak into another active file's panel.
use dawsha_desktop::app::{self, App, Msg};
use dawsha_desktop::files_ui::{FilesMsg, HistoryRequest};
use dawsha_desktop::settings::Settings;

#[test]
fn switching_tabs_clears_the_previous_history_text_and_restore_question() {
    let mut app = App::new(None, String::new(), Settings::default());
    app.files.folder = Some("C:\\work".to_string());
    app.files.open_tab("one.txt", None);
    app.files.open_tab("two.txt", None);
    app.files.active = Some(0);
    let request = HistoryRequest {
        folder: "C:\\work".to_string(),
        path: "one.txt".to_string(),
        id: "v1".to_string(),
        number: 1,
    };
    app.files.history.read_request = Some(request.clone());
    let _ = app::update(
        &mut app,
        Msg::Files(FilesMsg::HistoryRead(
            request,
            Ok("private old text".into()),
        )),
    );
    let _ = app::update(
        &mut app,
        Msg::Files(FilesMsg::HistoryAskRestore("v1".into())),
    );

    let _ = app::update(&mut app, Msg::Files(FilesMsg::ActivateTab(1)));

    let _ = app::update(
        &mut app,
        Msg::Files(FilesMsg::HistoryRead(
            HistoryRequest {
                folder: "C:\\work".to_string(),
                path: "one.txt".to_string(),
                id: "v2".to_string(),
                number: 2,
            },
            Ok("late old text".into()),
        )),
    );

    assert!(app.files.history.text.is_none());
    assert!(app.files.history.confirm_restore.is_none());
}

#[test]
fn restore_worker_answer_does_not_replace_text_typed_while_snapshot_was_saving() {
    let mut app = App::new(None, String::new(), Settings::default());
    app.files.folder = Some("C:\\work".to_string());
    app.files.open_tab("one.txt", None);
    let document =
        dawsha_desktop::app::files::editor::EditorDocument::from_bytes(b"new typing", "one.txt")
            .expect("document should load");
    app.files.editors.insert("one.txt".into(), document);
    let request = HistoryRequest {
        folder: "C:\\work".to_string(),
        path: "one.txt".to_string(),
        id: "old-version".to_string(),
        number: 1,
    };
    app.files.history.text_request = Some(request.clone());

    let _ = app::update(
        &mut app,
        Msg::Files(FilesMsg::HistoryRestoreSnapshot(
            request,
            "old text".to_string(),
            "earlier buffer".to_string(),
            Ok(()),
        )),
    );

    assert_eq!(app.files.editors["one.txt"].editor.text(), "new typing");
}

#[test]
fn failed_restore_snapshot_leaves_the_editor_text_unchanged_and_reports_the_failure() {
    let mut app = App::new(None, String::new(), Settings::default());
    app.files.folder = Some("C:\\work".to_string());
    app.files.open_tab("one.txt", None);
    let document =
        dawsha_desktop::app::files::editor::EditorDocument::from_bytes(b"current", "one.txt")
            .expect("document should load");
    app.files.editors.insert("one.txt".into(), document);
    let request = HistoryRequest {
        folder: "C:\\work".to_string(),
        path: "one.txt".to_string(),
        id: "old-version".to_string(),
        number: 1,
    };
    app.files.history.text_request = Some(request.clone());

    let _ = app::update(
        &mut app,
        Msg::Files(FilesMsg::HistoryRestoreSnapshot(
            request,
            "old text".to_string(),
            "current".to_string(),
            Err("The history store is unavailable.".to_string()),
        )),
    );

    assert_eq!(app.files.editors["one.txt"].editor.text(), "current");
    assert!(app
        .files
        .notice
        .as_deref()
        .is_some_and(|notice| notice.contains("Could not keep")));
}
