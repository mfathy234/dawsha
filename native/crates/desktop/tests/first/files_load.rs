use dawsha_desktop::files_load::{
    create, read_viewer, rename, BINARY_NOTE, LARGE_BYTES, LARGE_NOTE, VIEW_LINES_MAX,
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
fn a_binary_file_gets_the_binary_note_and_no_lines() {
    let dir = project("binary");
    fs::write(dir.join("image.bin"), [0x89, b'P', 0, b'N', b'G']).expect("write");
    let file = read_viewer(&text(&dir), "image.bin", true).expect("read");
    assert!(file.lines.is_empty());
    assert_eq!(file.note.as_deref(), Some(BINARY_NOTE));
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
