use dawsha_desktop::files_load::{
    create, delete, read_viewer, rename, BINARY_NOTE, ENCODING_NOTE, LARGE_BYTES, LARGE_NOTE,
    VIEW_LINES_MAX,
};
use dawsha_files::EntryKind;
use std::fs;
use std::path::{Path, PathBuf};

fn project(name: &str) -> PathBuf {
    let dir = std::env::temp_dir().join(format!("dawsha-files-load-{}-{name}", std::process::id()));
    let _ = fs::remove_dir_all(&dir);
    fs::create_dir_all(&dir).expect("temp project");
    dir
}

fn text(path: &Path) -> String {
    path.to_string_lossy().into_owned()
}

#[test]
fn reads_a_text_file_line_by_line() {
    let dir = project("text");
    fs::write(dir.join("notes.txt"), "one\r\ntwo\nthree").expect("write");
    let file = read_viewer(&text(&dir), "notes.txt", true).expect("read");
    assert_eq!(file.lines, vec!["one", "two", "three"]);
    assert_eq!(file.note, None);
    assert_eq!(file.path, "notes.txt");
}

#[test]
fn an_empty_file_shows_no_lines_and_no_note() {
    let dir = project("empty");
    fs::write(dir.join("empty.txt"), "").expect("write");
    let file = read_viewer(&text(&dir), "empty.txt", true).expect("read");
    assert!(file.lines.is_empty());
    assert_eq!(file.note, None);
}

#[test]
fn arabic_names_and_text_are_read() {
    let dir = project("arabic");
    fs::create_dir_all(dir.join("مشروع")).expect("folder");
    fs::write(dir.join("مشروع").join("ملف نص.txt"), "مرحبا\nعالم").expect("write");
    let file = read_viewer(&text(&dir), "مشروع/ملف نص.txt", true).expect("read");
    assert_eq!(file.lines, vec!["مرحبا", "عالم"]);
}

#[test]
fn a_binary_file_gets_the_binary_note_and_no_lines() {
    let dir = project("binary");
    fs::write(dir.join("image.bin"), [0x89, b'P', 0, b'N', b'G']).expect("write");
    let file = read_viewer(&text(&dir), "image.bin", true).expect("read");
    assert!(file.lines.is_empty());
    assert_eq!(file.note.as_deref(), Some(BINARY_NOTE));
}

#[test]
fn text_that_is_not_utf8_gets_the_encoding_note() {
    let dir = project("latin");
    fs::write(dir.join("old.txt"), [b'c', b'a', b'f', 0xE9]).expect("write");
    let file = read_viewer(&text(&dir), "old.txt", true).expect("read");
    assert!(file.lines.is_empty());
    assert_eq!(file.note.as_deref(), Some(ENCODING_NOTE));
}

#[test]
fn a_large_file_shows_only_its_first_part() {
    let dir = project("large");
    let line = "a line of text\n";
    let count = (LARGE_BYTES as usize / line.len()) + 10;
    fs::write(dir.join("big.log"), line.repeat(count)).expect("write");
    let file = read_viewer(&text(&dir), "big.log", true).expect("read");
    assert_eq!(file.note.as_deref(), Some(LARGE_NOTE));
    assert!(!file.lines.is_empty());
    assert!(file.lines.len() <= VIEW_LINES_MAX);
}

#[test]
fn many_lines_are_capped_for_the_viewer() {
    let dir = project("many");
    fs::write(dir.join("long.txt"), "x\n".repeat(VIEW_LINES_MAX + 50)).expect("write");
    let file = read_viewer(&text(&dir), "long.txt", true).expect("read");
    assert_eq!(file.lines.len(), VIEW_LINES_MAX);
    assert!(file.note.is_some());
}

#[test]
fn a_missing_file_is_an_error_with_a_plain_sentence() {
    let dir = project("missing");
    let error = read_viewer(&text(&dir), "nope.txt", true).expect_err("missing");
    assert!(error.ends_with('.'));
}

#[test]
fn a_folder_cannot_be_read_as_a_file() {
    let dir = project("folder");
    fs::create_dir_all(dir.join("src")).expect("folder");
    assert!(read_viewer(&text(&dir), "src", true).is_err());
}

#[test]
fn paths_outside_the_project_are_refused() {
    let dir = project("escape");
    assert!(read_viewer(&text(&dir), "../secret.txt", true).is_err());
    assert!(read_viewer(&text(&dir), "C:/Windows/win.ini", true).is_err());
}

#[test]
fn create_makes_a_file_and_refuses_to_overwrite() {
    let dir = project("create");
    create(&text(&dir), "new.txt", EntryKind::File).expect("create");
    assert!(dir.join("new.txt").is_file());
    assert!(create(&text(&dir), "new.txt", EntryKind::File).is_err());
}

#[test]
fn rename_moves_an_arabic_named_file_into_a_folder() {
    let dir = project("rename");
    fs::create_dir_all(dir.join("docs")).expect("folder");
    fs::write(dir.join("ملف.txt"), "x").expect("write");
    rename(&text(&dir), "ملف.txt", "docs/ملف.txt").expect("move");
    assert!(dir.join("docs").join("ملف.txt").is_file());
    assert!(!dir.join("ملف.txt").exists());
}

#[test]
fn deleting_a_missing_entry_says_so_and_touches_nothing() {
    let dir = project("delete-missing");
    fs::write(dir.join("keep.txt"), "x").expect("write");
    let error = delete(&text(&dir), "gone.txt").expect_err("missing");
    assert!(error.ends_with('.'));
    assert!(dir.join("keep.txt").is_file());
}
