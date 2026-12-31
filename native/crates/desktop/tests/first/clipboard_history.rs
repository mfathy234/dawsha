use dawsha_desktop::clipboard_history::{
    looks_secret, ClipboardHistory, ClipboardSink, FILE_NAME, MAX_CLIP_CHARS,
};
use std::path::PathBuf;

fn temp_folder(name: &str) -> PathBuf {
    let dir = std::env::temp_dir().join(format!("dawsha-clip-test-{}-{name}", std::process::id()));
    let _ = std::fs::remove_dir_all(&dir);
    dir
}

#[derive(Default)]
struct Recorder {
    written: Vec<String>,
}

impl ClipboardSink for Recorder {
    fn write_text(&mut self, text: &str) {
        self.written.push(text.to_string());
    }
}

#[test]
fn text_over_the_size_limit_empty_text_and_secrets_are_never_kept() {
    let folder = temp_folder("skip");
    let mut history = ClipboardHistory::open(&folder);
    history.record(true, "   \n ", 1).expect("record");
    history
        .record(true, &"a".repeat(MAX_CLIP_CHARS + 1), 2)
        .expect("record");
    history
        .record(true, "ghp_abcdefghijklmnopqrstuvwxyz0123456789", 3)
        .expect("record");
    history
        .record(true, "password = hunter2222", 4)
        .expect("record");
    history
        .record(true, "-----BEGIN PRIVATE KEY-----", 5)
        .expect("record");
    assert!(history.is_empty());
    assert!(looks_secret("Bearer abcdefghijklmnopqrst"));
    assert!(!looks_secret("cargo test -p dawsha-desktop"));
}

#[test]
fn nothing_is_stored_or_written_while_the_setting_is_off() {
    let folder = temp_folder("off");
    let mut history = ClipboardHistory::open(&folder);
    history.record(false, "private text", 1).expect("record");
    assert!(history.is_empty());
    assert!(!folder.join(FILE_NAME).exists());
    assert!(ClipboardHistory::open(&folder).is_empty());
}

#[test]
fn clips_survive_a_reopen_and_saved_secrets_are_dropped_on_load() {
    #[cfg(target_os = "macos")]
    crate::keychain_support::ready();
    let folder = temp_folder("reopen");
    let mut history = ClipboardHistory::open(&folder);
    history.record(true, "kept text", 5).expect("record");
    let reopened = ClipboardHistory::open(&folder);
    assert_eq!(reopened.len(), 1);
    assert_eq!(reopened.entries()[0].text, "kept text");
    let saved = r#"[{"id":"x","text":"password=hunter2222","at":1,"pinned":false},{"id":"y","text":"kept","at":2,"pinned":false}]"#;
    std::fs::write(folder.join(FILE_NAME), encrypted(saved)).expect("write");
    let loaded = ClipboardHistory::open(&folder);
    assert_eq!(loaded.len(), 1);
    assert_eq!(loaded.entries()[0].text, "kept");
}

#[test]
fn a_copy_again_writes_the_text_and_moves_the_clip_to_the_top() {
    #[cfg(target_os = "macos")]
    crate::keychain_support::ready();
    let folder = temp_folder("copy");
    let mut history = ClipboardHistory::open(&folder);
    history.record(true, "alpha", 1).expect("record");
    history.record(true, "beta", 2).expect("record");
    let alpha = history.entries()[1].id.clone();
    let mut sink = Recorder::default();
    assert!(history.copy(&alpha, 9, &mut sink).expect("copy"));
    assert_eq!(sink.written, vec!["alpha".to_string()]);
    assert_eq!(history.entries()[0].text, "alpha");
    assert!(!history.copy("missing", 10, &mut sink).expect("copy"));
    assert_eq!(sink.written.len(), 1);
}

#[test]
fn delete_one_removes_only_that_clip_and_clear_unpinned_keeps_pinned() {
    #[cfg(target_os = "macos")]
    crate::keychain_support::ready();
    let folder = temp_folder("delete");
    let mut history = ClipboardHistory::open(&folder);
    history.record(true, "one", 1).expect("record");
    history.record(true, "two", 2).expect("record");
    let one = history.entries()[1].id.clone();
    history.remove(&one).expect("remove");
    assert_eq!(history.len(), 1);
    assert_eq!(history.text(&one), None);

    let pinned = r#"[{"id":"p","text":"keep me","at":1,"pinned":true},{"id":"q","text":"drop me","at":2,"pinned":false}]"#;
    std::fs::write(folder.join(FILE_NAME), encrypted(pinned)).expect("write");
    let mut loaded = ClipboardHistory::open(&folder);
    assert_eq!(loaded.clear_unpinned().expect("clear"), 1);
    assert_eq!(loaded.len(), 1);
    assert_eq!(loaded.entries()[0].text, "keep me");
    assert_eq!(ClipboardHistory::open(&folder).len(), 1);
}

#[test]
fn saved_history_is_encrypted_on_disk() {
    #[cfg(target_os = "macos")]
    crate::keychain_support::ready();
    let dir = std::env::temp_dir().join(format!("dawsha-clip-enc-{}", std::process::id()));
    let _ = std::fs::remove_dir_all(&dir);
    let mut history = dawsha_desktop::clipboard_history::ClipboardHistory::open(&dir);
    history
        .record(true, "plain marker text 7781", 1_700_000_000_000)
        .expect("recorded");
    let bytes =
        std::fs::read(dir.join(dawsha_desktop::clipboard_history::FILE_NAME)).expect("saved");
    assert!(!String::from_utf8_lossy(&bytes).contains("plain marker text 7781"));
    let again = dawsha_desktop::clipboard_history::ClipboardHistory::open(&dir);
    assert!(again
        .entries()
        .iter()
        .any(|clip| clip.text == "plain marker text 7781"));
    let _ = std::fs::remove_dir_all(&dir);
}

/// The history file is DPAPI-encrypted, so fixtures are written the same way.
fn encrypted(json: &str) -> Vec<u8> {
    dawsha_winsafe::protect(json.as_bytes()).expect("encrypt fixture")
}
