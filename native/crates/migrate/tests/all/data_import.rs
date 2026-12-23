//! Made-up profiles in temporary folders only.

use dawsha_migrate::{
    apply, apply_stopping_after, resume, scan, stage, undo, Kind, Merged, Resumed, SettingsCodec,
};
use serde_json::{json, Map, Value};
use std::fs;
use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicUsize, Ordering};

struct Overlay;

impl SettingsCodec for Overlay {
    fn merge(
        &self,
        current: &Map<String, Value>,
        released: &Map<String, Value>,
    ) -> Result<Merged, String> {
        let mut settings = current.clone();
        for (key, value) in released {
            settings.entry(key.clone()).or_insert_with(|| value.clone());
        }
        Ok(Merged {
            settings,
            notes: Vec::new(),
        })
    }
}

fn folders(name: &str) -> (PathBuf, PathBuf) {
    static NEXT: AtomicUsize = AtomicUsize::new(0);
    let root = std::env::temp_dir().join(format!(
        "dawsha-migrate-{name}-{}-{}",
        std::process::id(),
        NEXT.fetch_add(1, Ordering::Relaxed)
    ));
    let _ = fs::remove_dir_all(&root);
    let (source, native) = (root.join("released"), root.join("native"));
    fs::create_dir_all(&source).expect("source");
    fs::create_dir_all(&native).expect("native");
    (source, native)
}

fn put(folder: &Path, rel: &str, value: &Value) {
    let path = folder.join(rel);
    fs::create_dir_all(path.parent().expect("parent")).expect("folder");
    fs::write(path, value.to_string()).expect("write");
}

fn get(folder: &Path, rel: &str) -> Option<String> {
    fs::read_to_string(folder.join(rel)).ok()
}

fn snapshot(folder: &Path) -> Vec<(PathBuf, Vec<u8>)> {
    let mut found = Vec::new();
    let mut open = vec![folder.to_path_buf()];
    while let Some(next) = open.pop() {
        for entry in fs::read_dir(next).expect("list").flatten() {
            if entry.path().is_dir() {
                open.push(entry.path());
            } else {
                found.push((entry.path(), fs::read(entry.path()).expect("read")));
            }
        }
    }
    found.sort();
    found
}

const NOTES: &str = "notification-history.json";
const CONNECTIONS: &str = "db-connections.json";
const HISTORY: &str = "local-history/aaa/bbb.json";

fn profile(source: &Path) {
    put(
        source,
        "settings.json",
        &json!({"version": 2, "fontSize": 18}),
    );
    put(
        source,
        NOTES,
        &json!([{"id": 1, "message": "theirs", "at": 20, "source": "app"}]),
    );
    put(
        source,
        CONNECTIONS,
        &json!({"version": 1, "connections": [
            {"id": "a", "name": "Shop", "host": "theirs", "secret": "c2VjcmV0"},
            {"id": "b", "name": "Local", "secret": "c2VjcmV0"}
        ]}),
    );
    put(
        source,
        HISTORY,
        &json!({"entries": [{"id": "v1", "at": 1, "text": "old"}]}),
    );
}

fn here(native: &Path) {
    put(
        native,
        NOTES,
        &json!([{"id": 1, "message": "mine", "at": 10, "source": "app"}]),
    );
    put(
        native,
        CONNECTIONS,
        &json!({"version": 1, "connections": [{"id": "a", "name": "Shop", "host": "mine"}]}),
    );
}

fn run(source: &Path, native: &Path) -> Result<dawsha_migrate::Outcome, String> {
    let found = scan(source)?;
    let staged = stage(&found, &Kind::ALL, native)?;
    apply(native, &staged, &Overlay, "stamp")
}

#[test]
fn everything_comes_over_without_secrets_and_the_source_is_untouched() {
    let (source, native) = folders("full");
    profile(&source);
    here(&native);
    let before = snapshot(&source);
    run(&source, &native).expect("import");
    assert_eq!(snapshot(&source), before);
    let connections = get(&native, CONNECTIONS).expect("connections");
    assert!(connections.contains("mine") && !connections.contains("theirs"));
    assert!(connections.contains("Local") && !connections.contains("c2VjcmV0"));
    let notes = get(&native, NOTES).expect("notes");
    assert!(notes.contains("mine") && notes.contains("theirs"));
    assert!(get(&native, HISTORY).is_some());
}

#[test]
fn a_second_import_adds_nothing() {
    let (source, native) = folders("twice");
    profile(&source);
    here(&native);
    run(&source, &native).expect("first");
    let after = [NOTES, CONNECTIONS, HISTORY, "settings.json"].map(|rel| get(&native, rel));
    let second = run(&source, &native).expect("second");
    assert_eq!(second.backup, None);
    assert_eq!(
        after,
        [NOTES, CONNECTIONS, HISTORY, "settings.json"].map(|rel| get(&native, rel))
    );
}

#[test]
fn an_import_stopped_after_any_file_is_finished_at_the_next_start() {
    for limit in 0..=4 {
        let (source, native) = folders("stopped");
        profile(&source);
        here(&native);
        let found = scan(&source).expect("scan");
        let staged = stage(&found, &Kind::ALL, &native).expect("stage");
        apply_stopping_after(&native, &staged, &Overlay, "stamp", limit).expect_err("stopped");
        assert!(stage(&found, &Kind::ALL, &native).is_err());
        assert!(matches!(resume(&native), Ok(Some(Resumed::Finished(_)))));
        assert!(get(&native, NOTES).expect("notes").contains("theirs"));
        assert!(get(&native, HISTORY).is_some());
        assert!(get(&native, "settings.json").is_some());
        assert_eq!(resume(&native), Ok(None));
    }
}

#[test]
fn a_stopped_import_with_a_lost_copy_is_taken_back() {
    let (source, native) = folders("lost");
    profile(&source);
    here(&native);
    let notes = get(&native, NOTES);
    let staged = stage(&scan(&source).expect("scan"), &Kind::ALL, &native).expect("stage");
    apply_stopping_after(&native, &staged, &Overlay, "stamp", 2).expect_err("stopped");
    fs::remove_dir_all(native.join("import/staging/out")).expect("lose the copies");
    assert!(matches!(resume(&native), Ok(Some(Resumed::TakenBack(_)))));
    assert_eq!(get(&native, NOTES), notes);
    assert_eq!(get(&native, "settings.json"), None);
}

#[test]
fn a_damaged_or_newer_store_does_not_stop_the_others() {
    let (source, native) = folders("damaged");
    profile(&source);
    fs::write(source.join(NOTES), "{ not json").expect("damage");
    put(
        &source,
        CONNECTIONS,
        &json!({"version": 9, "connections": []}),
    );
    put(&source, "settings.json", &json!({"version": 99}));
    let outcome = run(&source, &native).expect("import");
    assert!(get(&native, HISTORY).is_some());
    assert_eq!(get(&native, NOTES), None);
    assert_eq!(get(&native, CONNECTIONS), None);
    assert_eq!(get(&native, "settings.json"), None);
    assert!(!outcome.lines.is_empty());
}

#[test]
fn a_failed_write_takes_the_earlier_ones_back() {
    let (source, native) = folders("readonly");
    profile(&source);
    here(&native);
    let notes = get(&native, NOTES);
    let locked = native.join(CONNECTIONS);
    let mut permissions = fs::metadata(&locked).expect("meta").permissions();
    permissions.set_readonly(true);
    fs::set_permissions(&locked, permissions.clone()).expect("lock");
    let result = run(&source, &native);
    #[allow(clippy::permissions_set_readonly_false)]
    permissions.set_readonly(false);
    fs::set_permissions(&locked, permissions).expect("unlock");
    if cfg!(windows) {
        result.expect_err("the write fails");
        assert_eq!(get(&native, NOTES), notes);
        assert_eq!(get(&native, "settings.json"), None);
        assert_eq!(resume(&native), Ok(None));
    }
}

#[test]
fn an_undo_without_its_backup_changes_nothing_and_does_not_block_the_next_import() {
    let (source, native) = folders("undo-no-backup");
    profile(&source);
    here(&native);
    run(&source, &native).expect("import");
    let (notes, connections) = (get(&native, NOTES), get(&native, CONNECTIONS));
    fs::remove_dir_all(native.join("backups")).expect("the person deletes the backups");
    assert!(undo(&native).is_err());
    assert_eq!(get(&native, NOTES), notes);
    assert_eq!(get(&native, CONNECTIONS), connections);
    assert_eq!(resume(&native), Ok(None));
    run(&source, &native).expect("a new import");
}

#[test]
fn undo_puts_the_files_back_and_keeps_later_changes() {
    let (source, native) = folders("undo");
    profile(&source);
    here(&native);
    let (notes, connections) = (get(&native, NOTES), get(&native, CONNECTIONS));
    run(&source, &native).expect("import");
    fs::write(native.join(NOTES), "[\"written later\"]").expect("later change");
    let undone = undo(&native).expect("undo");
    assert_eq!(get(&native, NOTES), notes);
    assert_eq!(get(&native, CONNECTIONS), connections);
    assert_eq!(get(&native, HISTORY), None);
    assert_eq!(get(&native, "settings.json"), None);
    let kept = undone.kept.expect("later change is kept");
    assert_eq!(get(&kept, NOTES).as_deref(), Some("[\"written later\"]"));
}
