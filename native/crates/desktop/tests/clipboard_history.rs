use dawsha_desktop::clipboard_history::{
    add_clip, clip_kind, clip_name, looks_secret, ClipKind, ClipboardHistory, ClipboardSink,
    FILE_NAME, MAX_CLIPS, MAX_CLIP_CHARS, MAX_TOTAL_CHARS, PREVIEW_CHARS,
};
use dawsha_desktop::ui::dialog::{confirm_label, Verb};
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
fn the_history_keeps_at_most_one_hundred_clips_and_drops_the_oldest() {
    let folder = temp_folder("count");
    let mut history = ClipboardHistory::open(&folder);
    for i in 0..(MAX_CLIPS + 5) {
        history
            .record(true, &format!("note number {i}"), 1_000 + i as i64)
            .expect("record");
    }
    assert_eq!(history.len(), MAX_CLIPS);
    assert!(history
        .entries()
        .iter()
        .all(|clip| clip.text != "note number 0"));
    assert_eq!(
        history.entries()[0].text,
        format!("note number {}", MAX_CLIPS + 4)
    );
}

#[test]
fn the_total_size_is_capped_and_the_oldest_go_first() {
    let folder = temp_folder("total");
    let mut history = ClipboardHistory::open(&folder);
    for i in 0..15 {
        let text = format!("{i:04}{}", "z".repeat(90_000));
        history.record(true, &text, 10 + i as i64).expect("record");
    }
    let total: usize = history
        .entries()
        .iter()
        .map(|clip| clip.text.chars().count())
        .sum();
    assert!(total <= MAX_TOTAL_CHARS);
    assert_eq!(history.len(), 11);
    assert!(history
        .entries()
        .iter()
        .all(|clip| !clip.text.starts_with("0000")));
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
fn text_at_the_size_limit_is_kept() {
    let folder = temp_folder("limit-exact");
    let mut history = ClipboardHistory::open(&folder);
    history
        .record(true, &"z".repeat(MAX_CLIP_CHARS), 1)
        .expect("record");
    assert_eq!(history.len(), 1);
}

#[test]
fn copying_the_same_text_again_moves_it_to_the_top_without_a_second_entry() {
    let folder = temp_folder("dedupe");
    let mut history = ClipboardHistory::open(&folder);
    history.record(true, "first", 1).expect("record");
    history.record(true, "second", 2).expect("record");
    let first_id = history.entries()[1].id.clone();
    history.record(true, "first", 3).expect("record");
    assert_eq!(history.len(), 2);
    assert_eq!(history.entries()[0].text, "first");
    assert_eq!(history.entries()[0].id, first_id);
    assert_eq!(history.entries()[0].at, 3);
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
fn pinning_keeps_each_clip_in_place_and_the_pinned_tab_lists_only_the_pinned() {
    let folder = temp_folder("pin");
    let mut history = ClipboardHistory::open(&folder);
    history.record(true, "older", 1).expect("record");
    history.record(true, "newer", 2).expect("record");
    let older = history.entries()[1].id.clone();
    history.toggle_pin(&older).expect("pin");
    assert_eq!(history.entries()[0].text, "newer");
    assert!(history.entries()[1].pinned);
    let pinned = history.page("", true, 0, 100);
    assert_eq!(pinned.total, 1);
    assert_eq!(pinned.items[0].id, older);
    assert_eq!(pinned.pinned, 1);
    assert!(ClipboardHistory::open(&folder).entries()[1].pinned);
    history.toggle_pin(&older).expect("unpin");
    assert!(!history.entries()[1].pinned);
    assert!(history.page("", true, 0, 100).items.is_empty());
}

#[test]
fn a_copy_inside_the_files_editor_is_recorded_only_while_the_setting_is_on() {
    let folder = temp_folder("editor-copy");
    let mut history = ClipboardHistory::open(&folder);
    history
        .record(false, "select * from users", 1)
        .expect("record");
    assert!(history.is_empty());
    history
        .record(true, "select * from users", 2)
        .expect("record");
    assert_eq!(history.len(), 1);
    assert_eq!(history.entries()[0].text, "select * from users");
}

#[test]
fn the_panel_page_searches_limits_and_previews_the_text() {
    let folder = temp_folder("page");
    let mut history = ClipboardHistory::open(&folder);
    history
        .record(true, "cargo build -p dawsha-desktop", 1)
        .expect("record");
    history
        .record(true, "https://example.com/docs", 2)
        .expect("record");
    history
        .record(true, &"z".repeat(PREVIEW_CHARS + 10), 3)
        .expect("record");

    let all = history.page("", false, 0, 100);
    assert_eq!(all.total, 3);
    assert_eq!(all.all, 3);
    assert_eq!(all.items[0].preview.chars().count(), PREVIEW_CHARS + 1);
    assert!(all.items[0].truncated);
    assert_eq!(all.items[0].length, PREVIEW_CHARS + 10);

    let found = history.page("CARGO build", false, 0, 100);
    assert_eq!(found.total, 1);
    assert_eq!(found.items[0].kind, ClipKind::Command);

    let paged = history.page("", false, 1, 1);
    assert_eq!(paged.items.len(), 1);
    assert_eq!(paged.total, 3);
}

#[test]
fn clips_are_labelled_by_kind_and_named_by_their_first_line() {
    assert_eq!(clip_kind("https://example.com"), ClipKind::Url);
    assert_eq!(clip_kind("{\"a\": 1}"), ClipKind::Json);
    assert_eq!(clip_kind("select * from users where id = 1"), ClipKind::Sql);
    assert_eq!(clip_kind("git status"), ClipKind::Command);
    assert_eq!(clip_kind("C:\\Users\\me\\file.txt"), ClipKind::Path);
    assert_eq!(clip_kind("hello there"), ClipKind::Text);
    assert_eq!(clip_name("  first line  \nsecond", 40), "first line");
    assert_eq!(
        clip_name(&"x".repeat(50), 10),
        format!("{}…", "x".repeat(9))
    );
}

#[test]
fn the_delete_and_clear_confirmations_name_the_item_on_the_button() {
    assert_eq!(
        confirm_label(Verb::Delete, "git status"),
        "Delete “git status”"
    );
    assert_eq!(
        confirm_label(Verb::Clear, "12 unpinned clips"),
        "Clear “12 unpinned clips”"
    );
}

#[test]
fn add_clip_skips_empty_text_and_returns_the_same_list() {
    let list = add_clip(&[], "kept", 1, "a");
    assert_eq!(add_clip(&list, "   ", 2, "b"), list);
}

#[test]
fn saved_history_is_encrypted_on_disk() {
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
