use dawsha_desktop::app::{self, App, Msg};
use dawsha_desktop::files_ui::{EncodingReadRequest, FilesMsg};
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
    app.layout = dawsha_desktop::app::Layout::Files;
    app.files.folder = Some(folder);
    app.files.open_tab("note.txt", None);
    let prior = dawsha_desktop::app::files::editor::EditorDocument::from_bytes(b"old", "note.txt")
        .expect("existing document should load");
    let _ = app::update(
        &mut app,
        Msg::Files(FilesMsg::EditorLoaded("note.txt".into(), Ok(prior))),
    );
    let _ = app::update(
        &mut app,
        Msg::Files(FilesMsg::ReopenEncoding("windows-1256".into())),
    );
    let (stamp, number) = app.files.encoding_requests["note.txt"];
    let request = EncodingReadRequest {
        path: "note.txt".into(),
        stamp,
        number,
    };

    let _task = app::update(
        &mut app,
        Msg::Files(FilesMsg::EditorEncodingOpened(request, Ok(document))),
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
fn late_encoding_open_does_not_replace_text_typed_while_loading() {
    let root = std::env::temp_dir().join(format!("dawsha-encoding-late-{}", std::process::id()));
    std::fs::create_dir_all(&root).expect("temp folder should be available");
    std::fs::write(root.join("note.txt"), b"original").expect("fixture writes");
    let folder = root.to_string_lossy().into_owned();
    let document =
        dawsha_desktop::files_load::read_editor(&folder, "note.txt").expect("file should open");
    let mut app = App::new(None, String::new(), Settings::default());
    app.files.folder = Some(folder);
    app.files.open_tab("note.txt", None);
    let _ = app::update(
        &mut app,
        Msg::Files(FilesMsg::EditorLoaded("note.txt".into(), Ok(document))),
    );
    let _ = app::update(
        &mut app,
        Msg::Files(FilesMsg::ReopenEncoding("windows-1256".into())),
    );
    let (stamp, number) = app.files.encoding_requests["note.txt"];
    let request = EncodingReadRequest {
        path: "note.txt".into(),
        stamp,
        number,
    };
    let _ = app::update(&mut app, Msg::Files(FilesMsg::EditorPaste(" typed".into())));
    let late = dawsha_desktop::files_load::read_editor_with_encoding(
        &std::env::temp_dir()
            .join(format!("dawsha-encoding-late-{}", std::process::id()))
            .to_string_lossy(),
        "note.txt",
        "windows-1256",
    );

    let _ = app::update(
        &mut app,
        Msg::Files(FilesMsg::EditorEncodingOpened(request, late)),
    );

    assert_eq!(
        app.files
            .editors
            .get("note.txt")
            .expect("tab remains open")
            .editor
            .text(),
        " typedoriginal"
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
    app.layout = dawsha_desktop::app::Layout::Files;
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

    app.files.editor_focus = true;
    let before = active.editor.text().to_string();
    let _ = app::update(
        &mut app,
        Msg::Key(iced::keyboard::Event::KeyPressed {
            key: iced::keyboard::Key::Named(iced::keyboard::key::Named::ArrowRight),
            modified_key: iced::keyboard::Key::Named(iced::keyboard::key::Named::ArrowRight),
            physical_key: iced::keyboard::key::Physical::Code(
                iced::keyboard::key::Code::ArrowRight,
            ),
            location: iced::keyboard::Location::Standard,
            modifiers: iced::keyboard::Modifiers::empty(),
            text: None,
            repeat: false,
        }),
    );
    let _ = app::update(
        &mut app,
        Msg::Key(iced::keyboard::Event::KeyPressed {
            key: iced::keyboard::Key::Character("a".into()),
            modified_key: iced::keyboard::Key::Character("a".into()),
            physical_key: iced::keyboard::key::Physical::Code(iced::keyboard::key::Code::KeyA),
            location: iced::keyboard::Location::Standard,
            modifiers: iced::keyboard::Modifiers::CTRL,
            text: None,
            repeat: false,
        }),
    );
    let _ = app::update(
        &mut app,
        Msg::Key(iced::keyboard::Event::KeyPressed {
            key: iced::keyboard::Key::Character("x".into()),
            modified_key: iced::keyboard::Key::Character("x".into()),
            physical_key: iced::keyboard::key::Physical::Code(iced::keyboard::key::Code::KeyX),
            location: iced::keyboard::Location::Standard,
            modifiers: iced::keyboard::Modifiers::empty(),
            text: Some("x".into()),
            repeat: false,
        }),
    );
    let active = app
        .files
        .editors
        .get("large.txt")
        .expect("tab should remain open");
    assert_eq!(active.editor.text(), before);
    assert_eq!(app.files.notice.as_deref(), Some("This file is read-only."));
    assert!(!active.editor.selections().primary().is_empty());
}
