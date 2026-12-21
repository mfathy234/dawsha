mod common;

use common::utf16;
use dawsha_editor::{document, Editor, Encoding, LineEnding, LoadError};

#[test]
fn utf8_with_lf_round_trips_unchanged() {
    let bytes = "a\nb\n".as_bytes();
    let decoded = document::decode(bytes).expect("utf-8 should decode");
    assert_eq!(decoded.text, "a\nb\n");
    assert_eq!(decoded.encoding, Encoding::Utf8);
    assert_eq!(decoded.line_ending, LineEnding::Lf);
    assert!(!decoded.mixed_line_endings);
    assert_eq!(
        document::encode_with_endings(
            &decoded.text,
            decoded.encoding,
            &decoded.line_endings,
            decoded.line_ending,
        ),
        bytes
    );
}

#[test]
fn crlf_is_read_as_lf_and_written_back_as_crlf() {
    let bytes = b"a\r\nb\r\n";
    let decoded = document::decode(bytes).expect("crlf should decode");
    assert_eq!(decoded.text, "a\nb\n");
    assert_eq!(decoded.line_ending, LineEnding::Crlf);
    assert_eq!(
        document::encode(&decoded.text, decoded.encoding, decoded.line_ending),
        bytes.to_vec()
    );
}

#[test]
fn lone_carriage_return_is_a_line_break() {
    let bytes = b"a\rb";
    let decoded = document::decode(bytes).expect("cr should decode");
    assert_eq!(decoded.text, "a\nb");
    assert_eq!(decoded.line_ending, LineEnding::Cr);
    assert_eq!(
        document::encode(&decoded.text, decoded.encoding, decoded.line_ending),
        bytes.to_vec()
    );
}

#[test]
fn mixed_line_endings_are_preserved_when_saved() {
    let decoded = document::decode(b"a\r\nb\nc").expect("mixed should decode");
    assert!(decoded.mixed_line_endings);
    assert_eq!(decoded.line_ending, LineEnding::Crlf);
    assert_eq!(
        document::encode_with_endings(
            &decoded.text,
            decoded.encoding,
            &decoded.line_endings,
            decoded.line_ending,
        ),
        b"a\r\nb\nc".to_vec()
    );
}

#[test]
fn editor_keeps_mixed_endings_and_new_lines_take_the_first_ending() {
    let mut editor = Editor::from_bytes(b"a\r\nb\nc").expect("mixed text should decode");
    assert_eq!(editor.to_bytes(), b"a\r\nb\nc");

    editor.set_selections(dawsha_editor::Selections::single(
        dawsha_editor::Selection { anchor: 2, head: 3 },
    ));
    editor.insert_text("x\ny").expect("insert should apply");

    assert_eq!(editor.to_bytes(), b"a\r\nx\r\ny\r\nc");
}

#[test]
fn editing_one_line_keeps_an_untouched_lines_ending() {
    let mut editor = Editor::from_bytes(b"a\r\nb\nc").expect("mixed text should decode");
    editor.set_selections(dawsha_editor::Selections::single(
        dawsha_editor::Selection { anchor: 0, head: 1 },
    ));
    editor.insert_text("x").expect("replace should apply");

    assert_eq!(editor.to_bytes(), b"x\r\nb\nc");
}

#[test]
fn utf8_bom_is_kept_and_written_back() {
    let mut bytes = vec![0xEF, 0xBB, 0xBF];
    bytes.extend_from_slice("مرحبا\n".as_bytes());
    let decoded = document::decode(&bytes).expect("bom should decode");
    assert_eq!(decoded.encoding, Encoding::Utf8Bom);
    assert_eq!(decoded.text, "مرحبا\n");
    assert_eq!(
        document::encode(&decoded.text, decoded.encoding, decoded.line_ending),
        bytes
    );
}

#[test]
fn utf16_le_with_bom_round_trips_arabic_emoji_and_crlf() {
    let bytes = utf16("سلام 😀\r\nx", true);
    let decoded = document::decode(&bytes).expect("utf-16le should decode");
    assert_eq!(decoded.encoding, Encoding::Utf16Le);
    assert_eq!(decoded.text, "سلام 😀\nx");
    assert_eq!(decoded.line_ending, LineEnding::Crlf);
    assert_eq!(
        document::encode(&decoded.text, decoded.encoding, decoded.line_ending),
        bytes
    );
}

#[test]
fn utf16_be_with_bom_round_trips() {
    let bytes = utf16("ab\ncd", false);
    let decoded = document::decode(&bytes).expect("utf-16be should decode");
    assert_eq!(decoded.encoding, Encoding::Utf16Be);
    assert_eq!(decoded.text, "ab\ncd");
    assert_eq!(
        document::encode(&decoded.text, decoded.encoding, decoded.line_ending),
        bytes
    );
}

#[test]
fn nul_bytes_mean_binary() {
    assert_eq!(document::decode(b"a\0b"), Err(LoadError::Binary));
}

#[test]
fn invalid_utf8_is_refused_not_replaced() {
    assert_eq!(document::decode(&[0xC3, 0x28]), Err(LoadError::NotText));
}

#[test]
fn utf16_with_an_odd_byte_count_or_a_lone_surrogate_is_refused() {
    assert_eq!(
        document::decode(&[0xFF, 0xFE, 0x61]),
        Err(LoadError::NotText)
    );
    assert_eq!(
        document::decode(&[0xFF, 0xFE, 0x00, 0xD8]),
        Err(LoadError::NotText)
    );
}

#[test]
fn empty_file_is_empty_lf_text() {
    let decoded = document::decode(b"").expect("empty should decode");
    assert_eq!(decoded.text, "");
    assert_eq!(decoded.line_ending, LineEnding::Lf);
}

#[test]
fn load_errors_read_as_sentences() {
    assert!(LoadError::Binary.to_string().ends_with('.'));
    assert!(LoadError::NotText.to_string().ends_with('.'));
}

#[test]
fn editor_saves_utf16_crlf_after_an_edit() {
    let bytes = utf16("x\r\ny", true);
    let mut editor = Editor::from_bytes(&bytes).expect("should open");
    editor.set_selections(dawsha_editor::Selections::at(1));
    editor.insert_text("ع").expect("edit should apply");
    assert_eq!(editor.to_bytes(), utf16("xع\r\ny", true));
    assert!(editor.is_dirty());
}
