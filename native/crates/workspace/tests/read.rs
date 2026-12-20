mod common;

use common::make_repo;
use dawsha_workspace::{read_project_file, read_project_head, Unreadable, MAX_EDIT_BYTES};
use std::fs;

#[test]
fn reads_a_file_and_refuses_paths_outside_the_project() {
    let repo = make_repo("read-basic");
    let repo_text = repo.to_string_lossy().into_owned();
    let read = read_project_file(&repo_text, "src/a.ts").expect("file should read");
    assert_eq!(read.text.as_deref(), Some("one\n"));
    assert_eq!(read.size, 4);
    assert!(read.mtime_ms > 0.0);
    assert!(!read.read_only);
    assert!(read_project_file(&repo_text, "../secret.txt").is_err());
    assert!(read_project_file(&repo_text, "/etc/passwd").is_err());
}

#[test]
fn reports_a_binary_file_without_its_text() {
    let repo = make_repo("read-binary");
    fs::write(repo.join("logo.png"), [0x89, 0x50, 0x00, 0x01]).expect("binary file");
    let read = read_project_file(&repo.to_string_lossy(), "logo.png").expect("binary should read");
    assert_eq!(read.text, None);
    assert_eq!(read.reason, Some(Unreadable::Binary));
}

#[test]
fn reports_a_file_that_is_not_utf8() {
    let repo = make_repo("read-latin");
    fs::write(repo.join("legacy.txt"), [0x63, 0x61, 0x66, 0xe9, 0x0a]).expect("latin file");
    let read = read_project_file(&repo.to_string_lossy(), "legacy.txt").expect("file should read");
    assert_eq!(read.reason, Some(Unreadable::Encoding));
}

#[test]
fn still_reads_utf8_with_a_bom_and_multibyte_text() {
    let repo = make_repo("read-bom");
    fs::write(repo.join("u.txt"), "\u{feff}café ✓\n").expect("utf8 file");
    let read = read_project_file(&repo.to_string_lossy(), "u.txt").expect("file should read");
    assert_eq!(read.text.as_deref(), Some("\u{feff}café ✓\n"));
}

#[test]
fn opens_a_file_between_1_and_5_mb_whole_and_a_bigger_one_as_a_head() {
    let repo = make_repo("read-size");
    let repo_text = repo.to_string_lossy().into_owned();
    let medium = "a".repeat(2 * 1024 * 1024);
    fs::write(repo.join("medium.txt"), &medium).expect("medium file");
    let whole = read_project_file(&repo_text, "medium.txt").expect("medium should read");
    assert_eq!(whole.text.map(|text| text.len()), Some(medium.len()));

    let big = "line\n".repeat(usize::try_from(MAX_EDIT_BYTES / 5 + 1).expect("fits"));
    fs::write(repo.join("big.txt"), &big).expect("big file");
    let refused = read_project_file(&repo_text, "big.txt").expect("big should read");
    assert_eq!(refused.text, None);
    assert_eq!(refused.reason, Some(Unreadable::Large));

    let head = read_project_head(&repo_text, "big.txt").expect("head should read");
    assert!(head.truncated);
    assert!(head.read_only);
    let text = head.text.expect("head text");
    assert!(text.ends_with("line\n"));
    assert!(text.len() < big.len());
}

#[test]
fn a_head_of_a_binary_file_has_no_text() {
    let repo = make_repo("read-head-binary");
    fs::write(repo.join("data.bin"), [0x00, 0x01, 0x0a]).expect("binary");
    let head = read_project_head(&repo.to_string_lossy(), "data.bin").expect("head should read");
    assert_eq!(head.reason, Some(Unreadable::Binary));
}
