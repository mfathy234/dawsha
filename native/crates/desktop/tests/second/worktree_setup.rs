use dawsha_desktop::worktree_setup::{load_pending, setup_result, store_at};
use std::path::PathBuf;

fn temp_root(name: &str) -> PathBuf {
    let root = std::env::temp_dir().join(format!("dawsha-m3-setup-{}-{name}", std::process::id()));
    let _ = std::fs::remove_dir_all(&root);
    std::fs::create_dir_all(&root).expect("temp folder");
    root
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
