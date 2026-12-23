//! Saving text through a legacy encoding refuses characters that would be lost.
use dawsha_desktop::files_load::{save_editor_with_encoding, DiskStamp, SaveFailure};
use std::fs;

#[test]
fn unrepresentable_text_is_named_and_does_not_change_the_file() {
    let root = std::env::temp_dir().join(format!("dawsha-encoding-loss-{}", std::process::id()));
    let _ = fs::remove_dir_all(&root);
    fs::create_dir_all(&root).expect("temp project creates");
    let file = root.join("note.txt");
    fs::write(&file, b"old").expect("fixture writes");
    let folder = root.to_str().expect("temp path is UTF-8");
    let text = "new ع";
    let editor_bytes = dawsha_editor::document::encode(
        text,
        dawsha_editor::document::Encoding::Utf8,
        dawsha_editor::document::LineEnding::Lf,
    );

    let result = save_editor_with_encoding(
        folder,
        "note.txt",
        &editor_bytes,
        "old",
        Some(DiskStamp::of(b"old")),
        Some("windows-1252"),
    );

    assert_eq!(fs::read(&file).expect("file reads"), b"old");
    let Err(SaveFailure::Failed(message)) = result else {
        panic!("save should refuse lossy encoding");
    };
    assert!(
        message.contains("ع"),
        "error should name the lost character: {message}"
    );
    assert!(
        message.contains("Windows 1252"),
        "error should name the encoding: {message}"
    );
}

#[test]
fn utf8_bom_choice_keeps_the_existing_bom_state_explicit() {
    let plain = dawsha_desktop::file_encoding::encode("Arabic ع", "utf8")
        .expect("plain UTF-8 should encode");
    let marked = dawsha_desktop::file_encoding::encode("Arabic ع", "utf8bom")
        .expect("UTF-8 with BOM should encode");

    assert!(!plain.starts_with(&[0xef, 0xbb, 0xbf]));
    assert!(marked.starts_with(&[0xef, 0xbb, 0xbf]));
}

#[test]
fn utf16_saves_preserve_both_bom_and_no_bom_states() {
    let plain = dawsha_desktop::file_encoding::encode_with_bom("ع", "utf16le", false)
        .expect("UTF-16 without BOM should encode");
    let marked = dawsha_desktop::file_encoding::encode_with_bom("ع", "utf16le", true)
        .expect("UTF-16 with BOM should encode");

    assert_eq!(plain, [0x39, 0x06]);
    assert_eq!(marked, [0xff, 0xfe, 0x39, 0x06]);
}
