use dawsha_desktop::app::{self, App, Msg};
use dawsha_desktop::files_ui::FilesMsg;
use dawsha_desktop::settings::Settings;

#[test]
fn reopen_encoding_message_replaces_the_active_document_with_decoded_arabic_text() {
    let root = std::env::temp_dir().join(format!("dawsha-encoding-window-{}", std::process::id()));
    std::fs::create_dir_all(&root).expect("temp folder should be available");
    std::fs::write(root.join("note.txt"), [0xe3, 0xd1, 0xcd, 0xc8, 0xc7])
        .expect("encoded file should be writable");
    let folder = root.to_string_lossy().into_owned();
    let document =
        dawsha_desktop::files_load::read_editor_with_encoding(&folder, "note.txt", "windows-1256")
            .expect("Windows Arabic text should open");
    let mut app = App::new(None, String::new(), Settings::default());
    app.files.folder = Some(folder);
    app.files.open_tab("note.txt", None);

    let _task = app::update(
        &mut app,
        Msg::Files(FilesMsg::EditorEncodingOpened(
            "note.txt".into(),
            Ok(document),
        )),
    );

    let active = app
        .files
        .editors
        .get("note.txt")
        .expect("document should be open");
    assert_eq!(active.editor.text(), "مرحبا");
    assert_eq!(active.encoding, "windows-1256");
    assert_eq!(
        app.files.notice.as_deref(),
        Some("Reopened note.txt using another encoding.")
    );
}

#[test]
fn a_large_file_opens_through_a_bounded_read_only_head_in_the_window() {
    let root = std::env::temp_dir().join(format!("dawsha-large-window-{}", std::process::id()));
    std::fs::create_dir_all(&root).expect("temp folder should be available");
    std::fs::write(root.join("large.txt"), "a".repeat(6 * 1024 * 1024))
        .expect("large file should be writable");
    let folder = root.to_string_lossy().into_owned();
    let document = dawsha_desktop::files_load::read_editor(&folder, "large.txt")
        .expect("large text file should open using its head");
    let mut app = App::new(None, String::new(), Settings::default());
    app.files.folder = Some(folder);
    app.files.open_tab("large.txt", None);

    let _task = app::update(
        &mut app,
        Msg::Files(FilesMsg::EditorLoaded("large.txt".into(), Ok(document))),
    );

    let active = app
        .files
        .editors
        .get("large.txt")
        .expect("head should be shown");
    assert!(active.read_only);
    assert!(active.truncated);
    assert!(active.editor.text().len() <= 2 * 1024 * 1024);
}
