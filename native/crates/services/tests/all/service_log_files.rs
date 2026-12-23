//! User-selected service logs: window-scoped tokens, tails, appended reads, encodings and suggestions (serviceLogFiles.test.ts, serviceLogTail.test.ts).

use std::fs::{self, OpenOptions};
use std::io::Write;
use std::path::Path;

use crate::common::TempTree;
use dawsha_services::service_log_files::{
    local_path, read_from, suggest_log, ServiceLogFiles, TAIL_BYTES,
};

fn utf16_bytes(text: &str, bom: bool) -> Vec<u8> {
    let mut out = if bom { vec![0xff, 0xfe] } else { Vec::new() };
    for unit in text.encode_utf16() {
        out.extend_from_slice(&unit.to_le_bytes());
    }
    out
}

fn write_log(path: &Path, bytes: &[u8]) {
    fs::write(path, bytes).expect("write log");
}

fn fixture(tree: &TempTree) -> std::path::PathBuf {
    let path = tree.join("ERRORLOG");
    write_log(&path, &utf16_bytes("\u{feff}2026 SQL Server بدء\n", false));
    path
}

#[test]
fn reads_extensionless_sql_logs_only_by_a_window_scoped_opaque_token() {
    let tree = TempTree::new("log-token");
    let path = fixture(&tree);
    let files = ServiceLogFiles::new();
    let selected = files.select(1, &path.to_string_lossy()).expect("select");
    assert_eq!(selected.name, "ERRORLOG");
    assert!(!selected.id.contains(&*tree.path().to_string_lossy()));
    assert_eq!(
        files.read(1, &selected.id).expect("read"),
        "2026 SQL Server بدء\n"
    );
    assert!(files.read(2, &selected.id).is_err());
    assert!(files.read(1, &path.to_string_lossy()).is_err());
}

#[test]
fn only_the_selecting_window_can_revoke_access() {
    let tree = TempTree::new("log-release");
    let path = fixture(&tree);
    let files = ServiceLogFiles::new();
    let selected = files.select(1, &path.to_string_lossy()).expect("select");
    files.release(2, &selected.id);
    assert!(files
        .read(1, &selected.id)
        .expect("still readable")
        .contains("SQL Server"));
    files.release(1, &selected.id);
    assert!(files.read(1, &selected.id).is_err());
}

#[test]
fn reads_at_most_128_kib_follows_replacement_and_refuses_links() {
    let tree = TempTree::new("log-tail");
    let path = fixture(&tree);
    let files = ServiceLogFiles::new();
    let selected = files.select(1, &path.to_string_lossy()).expect("select");
    fs::rename(&path, tree.join("ERRORLOG.1")).expect("rotate");
    assert!(files.read(1, &selected.id).is_err());
    let tail = format!("{}end", "x".repeat(TAIL_BYTES as usize - 3));
    write_log(&path, format!("private{tail}").as_bytes());
    assert_eq!(files.read(1, &selected.id).expect("read"), tail);
    assert!(files.select(1, &tree.path().to_string_lossy()).is_none());
}

#[cfg(windows)]
#[test]
fn refuses_a_junction_in_place_of_the_log() {
    let tree = TempTree::new("log-junction");
    let path = fixture(&tree);
    let files = ServiceLogFiles::new();
    let selected = files.select(1, &path.to_string_lossy()).expect("select");
    fs::remove_file(&path).expect("remove log");
    let outside = TempTree::new("log-junction-target");
    tree.link_dir("ERRORLOG", outside.path());
    assert!(files.read(1, &selected.id).is_err());
    assert!(files.select(1, &path.to_string_lossy()).is_none());
}

#[test]
fn sends_the_tail_once_then_only_the_new_bytes_and_holds_back_a_half_written_line() {
    let tree = TempTree::new("log-append");
    let path = tree.join("app.log");
    write_log(&path, b"first\n");
    let first = read_from(&path, None).expect("tail");
    assert!(first.reset);
    assert_eq!(first.output, "first\n");
    let mut file = OpenOptions::new()
        .append(true)
        .open(&path)
        .expect("open for append");
    file.write_all(b"second\npart").expect("append");
    drop(file);
    let next = read_from(&path, Some(first.offset)).expect("append read");
    assert!(!next.reset);
    assert_eq!(next.output, "second\n");
    let mut file = OpenOptions::new().append(true).open(&path).expect("reopen");
    file.write_all(b"ial\n").expect("finish line");
    drop(file);
    let finished = read_from(&path, Some(next.offset)).expect("finish read");
    assert_eq!(finished.output, "partial\n");
}

#[test]
fn suggests_the_newest_log_beside_a_dotnet_bin_folder_and_only_for_local_paths() {
    let tree = TempTree::with_files(
        "log-suggest",
        &[
            ("app/bin/Debug/net8.0/App.exe", "x"),
            ("app/logs/old.log", "old"),
        ],
    );
    std::thread::sleep(std::time::Duration::from_millis(1100));
    fs::write(tree.join("app/logs/new.log"), "new").expect("write newer log");
    let exe = tree.join("app/bin/Debug/net8.0/App.exe");
    let suggested = suggest_log(&format!("\"{}\" --urls x", exe.to_string_lossy()));
    assert_eq!(
        suggested.map(|p| p
            .file_name()
            .map(|n| n.to_string_lossy().into_owned())
            .unwrap_or_default()),
        Some("new.log".to_string())
    );
    assert!(suggest_log("\\\\server\\share\\App.exe").is_none());
    assert!(!local_path("\\\\server\\share\\App.exe"));
}
