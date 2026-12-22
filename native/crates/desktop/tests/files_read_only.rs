//! Read-only documents reject every text insertion route.
use dawsha_desktop::app::{self, App, Msg};
use dawsha_desktop::files_ui::FilesMsg;
use dawsha_desktop::settings::Settings;

#[test]
fn paste_does_not_change_a_read_only_document() {
    let mut app = App::new(None, String::new(), Settings::default());
    app.files.open_tab("note.txt", None);
    let mut document =
        dawsha_desktop::app::files::editor::EditorDocument::from_bytes(b"safe", "note.txt")
            .expect("document should load");
    document.read_only = true;
    app.files.editors.insert("note.txt".into(), document);

    let _ = app::update(&mut app, Msg::Files(FilesMsg::EditorPaste("unsafe".into())));

    assert_eq!(app.files.editors["note.txt"].editor.text(), "safe");
}
