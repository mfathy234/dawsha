use dawsha_desktop::app::files::editor::EditorDocument;
use dawsha_desktop::app::files::editor::{map_pointer_offset, PointerClick};
use dawsha_desktop::files_load::{save_editor, DiskStamp};
use std::fs;
use std::path::PathBuf;

#[test]
fn an_editor_document_keeps_arabic_text_and_tracks_saved_state() {
    let mut document = EditorDocument::from_bytes("مرحبا\nworld".as_bytes(), "src/main.rs")
        .expect("valid UTF-8 text loads");
    assert!(!document.editor.is_dirty());
    document
        .editor
        .set_selections(dawsha_editor::Selections::at(5));
    document.editor.insert_text("!").expect("text inserts");
    assert!(document.editor.is_dirty());
    assert_eq!(document.editor.text(), "مرحبا!\nworld");
    document.editor.mark_saved();
    assert!(!document.editor.is_dirty());
}

#[test]
fn editor_document_rejects_binary_content_without_a_home_directory() {
    let result = EditorDocument::from_bytes(&[0, 1, 2], r"src\binary.dat");
    assert!(result.is_err());
}

#[test]
fn editor_tab_paths_keep_windows_separators() {
    let document = EditorDocument::from_bytes(b"", r"src\new file.rs");
    assert!(matches!(document, Ok(doc) if doc.path == r"src\new file.rs"));
}

#[test]
fn pointer_mapping_adds_the_scroll_offset_before_finding_the_line() {
    let document =
        EditorDocument::from_bytes(b"zero\none\ntwo\nthree", "note.txt").expect("text loads");
    let offset = map_pointer_offset(
        document.editor.buffer(),
        iced::Point::new(62.0, dawsha_desktop::ui::code_layout::PAD_TOP + 2.0),
        10.0,
        dawsha_desktop::ui::code_layout::line_height(10.0) * 2.0,
    );
    assert_eq!(document.editor.buffer().position_of(offset).line, 2);
}

#[test]
fn double_click_selects_the_word_under_the_pointer() {
    let mut document =
        EditorDocument::from_bytes("one middle two".as_bytes(), "note.txt").expect("text loads");
    document.pointer_click(6, PointerClick::Double, false, false);
    let selection = document.editor.selections().primary();
    assert_eq!(
        document
            .editor
            .buffer()
            .slice(selection.start(), selection.end()),
        "middle"
    );
}

#[test]
fn alt_click_keeps_the_existing_cursor_and_adds_another() {
    let mut document =
        EditorDocument::from_bytes(b"first\nsecond", "note.txt").expect("text loads");
    document
        .editor
        .set_selections(dawsha_editor::Selections::at(1));
    document.pointer_click(8, PointerClick::Single, true, false);
    assert_eq!(document.editor.selections().len(), 2);
    assert!(document
        .editor
        .selections()
        .items()
        .iter()
        .any(|selection| selection.head == 1));
    assert!(document
        .editor
        .selections()
        .items()
        .iter()
        .any(|selection| selection.head == 8));
}

#[test]
fn page_movement_uses_the_number_of_visible_lines() {
    let mut document = EditorDocument::from_bytes(
        (0..30)
            .map(|line| line.to_string())
            .collect::<Vec<_>>()
            .join("\n")
            .as_bytes(),
        "note.txt",
    )
    .expect("text loads");
    document.move_page(1, 7, false);
    assert_eq!(
        document
            .editor
            .buffer()
            .position_of(document.editor.selections().primary().head)
            .line,
        7
    );
}

#[test]
fn saving_uses_project_rules_and_keeps_the_file_in_its_temp_project() {
    let folder = temp_project("save");
    let file = folder.join("note.txt");
    fs::write(&file, "hello\r\n").expect("fixture writes");
    let bytes = dawsha_editor::Editor::from_text("مرحبا\nnext").to_bytes();
    save_editor(
        folder.to_str().expect("temp path is UTF-8"),
        "note.txt",
        &bytes,
        "hello\r\n",
        Some(DiskStamp::of(b"hello\r\n")),
    )
    .expect("text saves");
    assert_eq!(
        fs::read_to_string(&file).expect("saved text reads"),
        "مرحبا\r\nnext"
    );
    fs::remove_dir_all(folder).expect("temp project cleans up");
}

#[test]
fn saving_a_utf16_document_keeps_its_encoding() {
    let folder = temp_project("utf16");
    let file = folder.join("arabic.txt");
    let original = dawsha_editor::document::encode(
        "مرحبا\n",
        dawsha_editor::Encoding::Utf16Le,
        dawsha_editor::LineEnding::Crlf,
    );
    fs::write(&file, &original).expect("UTF-16 fixture writes");
    let mut document =
        EditorDocument::from_bytes(&original, "arabic.txt").expect("UTF-16 text loads");
    document
        .editor
        .set_selections(dawsha_editor::Selections::at(5));
    document.editor.insert_text("!").expect("text inserts");
    let saved = save_editor(
        folder.to_str().expect("temp path is UTF-8"),
        "arabic.txt",
        &document.editor.to_bytes(),
        &document.saved_text,
        Some(document.disk),
    )
    .expect("UTF-16 text saves")
    .text;
    let bytes = fs::read(&file).expect("saved bytes read");
    assert!(bytes.starts_with(&[0xFF, 0xFE]));
    assert_eq!(
        dawsha_editor::document::decode(&bytes).map(|value| value.text),
        Ok(saved.replace("\r\n", "\n").replace('\r', "\n"))
    );
    fs::remove_dir_all(folder).expect("temp project cleans up");
}

fn temp_project(name: &str) -> PathBuf {
    let folder =
        std::env::temp_dir().join(format!("dawsha-files-editor-{name}-{}", std::process::id()));
    let _ = fs::remove_dir_all(&folder);
    fs::create_dir_all(&folder).expect("temp project creates");
    folder
}
