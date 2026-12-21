use dawsha_desktop::settings::Settings;
use dawsha_desktop::worktree_setup::{
    command_for, load_pending, pending_json, setup_result, store_at,
};
use std::path::PathBuf;

fn temp_root(name: &str) -> PathBuf {
    let root = std::env::temp_dir().join(format!("dawsha-m3-setup-{}-{name}", std::process::id()));
    let _ = std::fs::remove_dir_all(&root);
    std::fs::create_dir_all(&root).expect("temp folder");
    root
}

#[test]
fn a_folder_uses_only_a_command_with_text() {
    let mut settings = Settings::default();
    settings
        .worktree_setup
        .insert("C:\\work\\app".into(), "npm ci".into());
    settings
        .worktree_setup
        .insert("C:\\work\\blank".into(), "   ".into());
    assert_eq!(command_for(&settings, "C:\\work\\app"), Some("npm ci"));
    assert_eq!(command_for(&settings, "C:\\work\\blank"), None);
    assert_eq!(command_for(&settings, "C:\\work\\other"), None);
}

#[test]
fn setup_waits_until_its_pane_exits_then_passes_only_on_zero() {
    assert_eq!(setup_result(None), None);
    assert_eq!(setup_result(Some(Some(0))), Some(true));
    assert_eq!(setup_result(Some(Some(1))), Some(false));
    assert_eq!(setup_result(Some(None)), Some(false));
}

#[test]
fn a_pending_checkout_is_saved_and_forgotten_in_the_data_file() {
    let root = temp_root("roundtrip");
    let path = root.join("pending-worktrees.json");
    let folder = root.join("مشروع-wt").to_string_lossy().to_string();
    let repo = root.join("مشروع").to_string_lossy().to_string();

    let mut store = store_at(path.clone());
    store.pending.register(&folder, &repo);
    let saved = load_pending(&path);
    assert_eq!(saved.len(), 1);
    assert_eq!(saved[0].path, folder);
    assert_eq!(saved[0].repo, repo);
    assert!(saved[0].launch.is_none());

    let mut reopened = store_at(path.clone());
    assert!(reopened.pending.has(&folder));
    reopened.pending.complete(&folder);
    assert!(load_pending(&path).is_empty());
    let _ = std::fs::remove_dir_all(&root);
}

#[test]
fn a_missing_or_broken_file_holds_nothing_and_bad_entries_are_skipped() {
    let root = temp_root("broken");
    let missing = root.join("none.json");
    assert!(load_pending(&missing).is_empty());

    let broken = root.join("broken.json");
    std::fs::write(&broken, "{ not json").expect("write");
    assert!(load_pending(&broken).is_empty());

    let mixed = root.join("mixed.json");
    std::fs::write(
        &mixed,
        r#"[{"path":"C:\\a-wt","repo":"C:\\a"},{"repo":"C:\\no-path"},{"path":7,"repo":"x"}]"#,
    )
    .expect("write");
    let entries = load_pending(&mixed);
    assert_eq!(entries.len(), 1);
    assert_eq!(entries[0].path, "C:\\a-wt");
    let _ = std::fs::remove_dir_all(&root);
}

#[test]
fn the_registry_file_is_a_list_of_path_and_repo() {
    let entries = load_pending(&{
        let root = temp_root("json");
        let path = root.join("p.json");
        std::fs::write(&path, r#"[{"path":"C:\\x-wt","repo":"C:\\x"}]"#).expect("write");
        path
    });
    let text = pending_json(&entries);
    let value: serde_json::Value = serde_json::from_str(&text).expect("json");
    assert_eq!(value[0]["path"], "C:\\x-wt");
    assert_eq!(value[0]["repo"], "C:\\x");
}
