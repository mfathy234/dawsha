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

#[test]
fn large_read_only_document_keeps_find_selection_copy_and_scroll_working() {
    let mut app = App::new(None, String::new(), Settings::default());
    app.layout = dawsha_desktop::app::Layout::Files;
    app.files.open_tab("large.txt", None);
    let mut document = dawsha_desktop::app::files::editor::EditorDocument::from_bytes(
        b"alpha target\nsecond target",
        "large.txt",
    )
    .expect("document should load");
    document.read_only = true;
    app.files.editors.insert("large.txt".into(), document);
    app.files.editor_focus = true;

    app.files.find_query = "target".into();
    let _task = app::update(&mut app, Msg::Files(FilesMsg::FindNext));
    let selected = app.files.editors["large.txt"].editor.selections().primary();
    assert_eq!(
        app.files.editors["large.txt"]
            .editor
            .buffer()
            .slice(selected.start(), selected.end()),
        "target"
    );

    app.files.editor_pointer = iced::Point::new(58.0, 0.0);
    let _task = app::update(&mut app, Msg::Files(FilesMsg::EditorPointerPressed));
    let _task = app::update(
        &mut app,
        Msg::Files(FilesMsg::EditorPointerMoved(iced::Point::new(151.6, 0.0))),
    );
    let selected = app.files.editors["large.txt"].editor.selections().primary();
    assert!(
        !selected.is_empty(),
        "drag selection should work in a read-only file"
    );

    let _task = app::update(&mut app, Msg::Files(FilesMsg::EditorScrolled(120.0, 320.0)));
    assert_eq!(app.files.editor_scroll_offset, 120.0);
    let before = app.files.editors["large.txt"].editor.text();
    let _task = app::update(
        &mut app,
        Msg::Key(iced::keyboard::Event::KeyPressed {
            key: iced::keyboard::Key::Character("c".into()),
            modified_key: iced::keyboard::Key::Character("c".into()),
            physical_key: iced::keyboard::key::Physical::Code(iced::keyboard::key::Code::KeyC),
            location: iced::keyboard::Location::Standard,
            modifiers: iced::keyboard::Modifiers::CTRL,
            text: None,
            repeat: false,
        }),
    );
    assert_eq!(app.files.editors["large.txt"].editor.text(), before);
    assert!(
        app.files.notice.is_none(),
        "reading and copying must not raise a read-only edit notice"
    );
}
