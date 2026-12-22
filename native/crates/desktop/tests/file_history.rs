use dawsha_desktop::app::{self, App, Msg};
use dawsha_desktop::files_ui::{FilesMode, FilesMsg, HistoryRequest};
use dawsha_desktop::settings::Settings;
use dawsha_files::{HistorySource, RecordOptions};
use std::sync::Arc;

fn temp_root() -> std::path::PathBuf {
    let root = std::env::temp_dir().join(format!("dawsha-history-window-{}", std::process::id()));
    std::fs::create_dir_all(&root).expect("temp folder should be available");
    root
}

#[test]
fn history_messages_show_versions_and_require_a_named_restore_confirmation() {
    let root = temp_root();
    std::fs::write(root.join("note.txt"), "current\n").expect("temp file should be writable");
    let store_root = root.join("history-store");
    let store = Arc::new(dawsha_files::HistoryStore::new(store_root));
    store.record(
        &root.to_string_lossy(),
        "note.txt",
        "older\n",
        RecordOptions {
            source: HistorySource::You,
            by: None,
            label: Some("Saved".into()),
            at: None,
        },
    );
    store.record(
        &root.to_string_lossy(),
        "note.txt",
        "older\nsecond\n",
        RecordOptions {
            source: HistorySource::Agent,
            by: Some("Helper".into()),
            label: Some("Agent edit".into()),
            at: None,
        },
    );
    let versions =
        dawsha_files::history_versions(&store, &root.to_string_lossy(), "note.txt", false);
    let id = versions
        .get(1)
        .map(|version| version.id.clone())
        .expect("seeded version should exist");
    let comparison_id = versions
        .first()
        .map(|version| version.id.clone())
        .expect("comparison version should exist");

    let mut app = App::new(None, String::new(), Settings::default());
    app.files.folder = Some(root.to_string_lossy().into_owned());
    app.files.open_tab("note.txt", None);
    app.files.mode = FilesMode::History;
    app.local_history = store;
    let listed = HistoryRequest {
        folder: root.to_string_lossy().into_owned(),
        path: "note.txt".into(),
        id: String::new(),
        number: 1,
    };
    app.files.history.list_request = Some(listed.clone());
    let _task = app::update(
        &mut app,
        Msg::Files(FilesMsg::HistoryListed(listed, Ok(versions))),
    );
    assert_eq!(app.files.history.versions.len(), 2);
    let read = HistoryRequest {
        folder: root.to_string_lossy().into_owned(),
        path: "note.txt".into(),
        id: id.clone(),
        number: 2,
    };
    app.files.history.read_request = Some(read.clone());
    let _task = app::update(
        &mut app,
        Msg::Files(FilesMsg::HistoryRead(read.clone(), Ok("older\n".into()))),
    );
    let _task = app::update(
        &mut app,
        Msg::Files(FilesMsg::HistoryAskRestore(id.clone())),
    );

    assert_eq!(app.files.history.selected.as_deref(), Some(id.as_str()));
    assert_eq!(app.files.history.text.as_deref(), Some("older\n"));
    assert_eq!(
        app.files.history.confirm_restore.as_deref(),
        Some(id.as_str())
    );
    let compared = HistoryRequest {
        folder: root.to_string_lossy().into_owned(),
        path: "note.txt".into(),
        id: comparison_id.clone(),
        number: 3,
    };
    app.files.history.compare_request = Some(compared.clone());
    let _task = app::update(
        &mut app,
        Msg::Files(FilesMsg::HistoryCompared(
            compared,
            Ok("older\nsecond\n".into()),
        )),
    );
    assert_eq!(
        app.files.history.comparison_target.as_deref(),
        Some(comparison_id.as_str())
    );
    assert_eq!(app.files.history.comparison, vec![(true, "second".into())]);
    let now = HistoryRequest {
        folder: root.to_string_lossy().into_owned(),
        path: "note.txt".into(),
        id: "now".into(),
        number: 4,
    };
    app.files.history.read_request = Some(now.clone());
    let _task = app::update(
        &mut app,
        Msg::Files(FilesMsg::HistoryRead(now, Ok("current\n".into()))),
    );
    assert_eq!(app.files.history.selected.as_deref(), Some("now"));
    assert!(app.files.history.text.is_some());
}
