use dawsha_core::ids::SessionId;
use dawsha_desktop::notify::{append_history, needs_entry, needs_text, user_data_dir, NeedsWatch};
use dawsha_system::load_notifications;
use std::path::PathBuf;

fn temp_folder(name: &str) -> PathBuf {
    let dir =
        std::env::temp_dir().join(format!("dawsha-native-test-{}-{name}", std::process::id()));
    let _ = std::fs::remove_dir_all(&dir);
    dir
}

#[test]
fn a_waiting_pane_is_recorded_but_not_announced_while_the_window_has_focus() {
    let mut watch = NeedsWatch::new();
    let events = watch.observe(SessionId(1), true, true, true);
    assert!(events.record);
    assert!(!events.toast);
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
fn looking_at_the_waiting_pane_re_arms_its_announcement() {
    let mut watch = NeedsWatch::new();
    assert!(watch.observe(SessionId(1), true, false, false).toast);
    assert!(!watch.observe(SessionId(1), true, true, true).toast);
    assert!(watch.observe(SessionId(1), true, false, false).toast);
}

#[test]
fn a_waiting_pane_in_a_focused_window_that_is_not_the_one_shown_stays_quiet_until_the_window_is_left(
) {
    let mut watch = NeedsWatch::new();
    assert!(!watch.observe(SessionId(1), true, true, false).toast);
    assert!(watch.observe(SessionId(1), true, false, false).toast);
}

#[test]
fn a_prompt_that_goes_away_and_comes_back_is_a_new_prompt() {
    let mut watch = NeedsWatch::new();
    assert!(watch.observe(SessionId(1), true, false, false).toast);
    let gone = watch.observe(SessionId(1), false, false, false);
    assert!(!gone.record && !gone.toast);
    let back = watch.observe(SessionId(1), true, false, false);
    assert!(back.record && back.toast);
}

#[test]
fn closed_panes_are_forgotten() {
    let mut watch = NeedsWatch::new();
    assert!(watch.observe(SessionId(1), true, false, false).toast);
    watch.retain(&[]);
    assert!(watch.observe(SessionId(1), true, false, false).toast);
}

#[test]
fn a_session_that_needs_you_says_so_with_its_project_and_agent() {
    let text = needs_text("Build", Some("dawsha"), "claude", "");
    assert_eq!(text.title, "Build needs you");
    assert_eq!(text.body, "Waiting for your approval");
    assert_eq!(text.attribution, "dawsha · Claude Code");
}

#[test]
fn the_toast_text_keeps_arabic_titles_whole() {
    let text = needs_text("مهمة", None, "codex", "");
    assert_eq!(text.title, "مهمة needs you");
    assert_eq!(text.attribution, "Codex");
}

#[test]
fn a_waiting_pane_is_written_to_the_history_in_the_electron_format() {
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
fn the_history_uses_the_electron_user_data_folder_and_its_overrides() {
    let roaming = |key: &str| (key == "APPDATA").then(|| r"C:\Roaming".to_string());
    assert_eq!(
        user_data_dir(roaming),
        PathBuf::from(r"C:\Roaming").join("Dawsha")
    );
    let override_dir = |key: &str| (key == "DAWSHA_USER_DATA").then(|| r"D:\data".to_string());
    assert_eq!(user_data_dir(override_dir), PathBuf::from(r"D:\data"));
    let profile = |key: &str| (key == "USERPROFILE").then(|| r"C:\Users\pat".to_string());
    assert_eq!(
        user_data_dir(profile),
        PathBuf::from(r"C:\Users\pat")
            .join("AppData")
            .join("Roaming")
            .join("Dawsha")
    );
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
