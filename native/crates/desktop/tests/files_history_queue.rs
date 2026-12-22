//! Save callbacks enqueue ordered background Local History work.
use dawsha_desktop::app::{self, App, Msg};
use dawsha_desktop::files_load::{DiskStamp, Saved};
use dawsha_desktop::files_ui::FilesMsg;
use dawsha_desktop::settings::Settings;

#[test]
fn saved_records_queue_in_order_while_one_background_flush_is_running() {
    let root = std::env::temp_dir().join(format!("dawsha-history-queue-{}", std::process::id()));
    std::fs::create_dir_all(&root).expect("temp project creates");
    let mut app = App::new(None, String::new(), Settings::default());
    app.files.folder = Some(root.to_string_lossy().into_owned());
    app.files.open_tab("note.txt", None);
    let mut doc =
        dawsha_desktop::app::files::editor::EditorDocument::from_bytes(b"one", "note.txt")
            .expect("document loads");
    doc.saving = true;
    let first = doc.editor.to_bytes();
    app.files.editors.insert("note.txt".into(), doc);
    let _ = app::update(
        &mut app,
        Msg::Files(FilesMsg::EditorSaved(
            root.to_string_lossy().into_owned(),
            "note.txt".into(),
            first,
            Ok(Saved {
                text: "one".into(),
                stamp: DiskStamp::of(b"one"),
            }),
        )),
    );

    app.files
        .editors
        .get_mut("note.txt")
        .expect("document stays open")
        .saving = true;
    let second = app.files.editors["note.txt"].editor.to_bytes();
    let _ = app::update(
        &mut app,
        Msg::Files(FilesMsg::EditorSaved(
            root.to_string_lossy().into_owned(),
            "note.txt".into(),
            second,
            Ok(Saved {
                text: "two".into(),
                stamp: DiskStamp::of(b"two"),
            }),
        )),
    );

    assert!(app.local_history_running);
    assert_eq!(
        app.local_history_current
            .as_ref()
            .map(|record| record.2.as_str()),
        Some("one")
    );
    assert_eq!(
        app.local_history_queue
            .front()
            .map(|record| record.2.as_str()),
        Some("two")
    );
}
