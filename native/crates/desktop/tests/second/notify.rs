use dawsha_core::ids::SessionId;
use dawsha_desktop::notify::{append_history, needs_entry, NeedsWatch};
use dawsha_system::load_notifications;
use std::path::PathBuf;

fn temp_folder(name: &str) -> PathBuf {
    let dir =
        std::env::temp_dir().join(format!("dawsha-native-test-{}-{name}", std::process::id()));
    let _ = std::fs::remove_dir_all(&dir);
    dir
}

#[test]
fn a_prompt_is_announced_once_while_the_window_is_in_the_background() {
    let mut watch = NeedsWatch::new();
    let first = watch.observe(SessionId(1), true, false, false);
    assert!(first.record && first.toast);
    let again = watch.observe(SessionId(1), true, false, false);
    assert!(!again.record && !again.toast);
}

#[test]
fn a_waiting_pane_is_written_to_the_history_in_the_dawsha_1_format() {
    let folder = temp_folder("history");
    append_history(&folder, |id| {
        needs_entry(id, "Build", Some("dawsha"), SessionId(7), 1_700_000_000_000)
    })
    .expect("history is written");
    append_history(&folder, |id| {
        needs_entry(id, "Docs", None, SessionId(8), 1_700_000_001_000)
    })
    .expect("history is written");
    let list = load_notifications(&folder);
    let _ = std::fs::remove_dir_all(&folder);
    assert_eq!(list.len(), 2);
    assert_eq!(list[0]["id"], 2);
    assert_eq!(list[0]["message"], "Docs needs you");
    assert_eq!(list[1]["message"], "Build in dawsha needs you");
    assert_eq!(list[1]["kind"], "needs");
    assert_eq!(list[1]["source"], "needs");
    assert_eq!(list[1]["group"], "dawsha");
    assert_eq!(list[1]["target"]["paneId"], "7");
}

#[test]
fn a_repeated_message_is_kept_once_and_a_secret_is_never_written() {
    let folder = temp_folder("repeated");
    for at in [1, 2] {
        append_history(&folder, |id| {
            serde_json::json!({"id": id, "message": "token=ghp_0123456789abcdefghij0123456789abcdef", "at": at})
        })
        .expect("history is written");
    }
    let list = load_notifications(&folder);
    let _ = std::fs::remove_dir_all(&folder);
    assert_eq!(list.len(), 1);
    assert_eq!(list[0]["at"], 2);
    let kept = list[0]["message"].as_str().unwrap_or_default();
    assert!(!kept.contains("0123456789abcdefghij"));
}
