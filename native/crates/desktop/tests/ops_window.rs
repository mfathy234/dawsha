//! Window-level tests for tracking Ops snapshots and applying watcher messages.

use dawsha_desktop::app::{update, App, Layout, Msg};
use dawsha_desktop::ops_feed::{list_ops, OpsSnapshot};
use dawsha_desktop::settings::Settings;
use iced::window;
use std::fs;

fn snapshot(session: &str, updated: i64, ended: bool) -> String {
    format!(
        r#"{{"v":1,"sessionId":"{session}","cwd":"C:\\Projects\\Arabic","updatedAt":{updated},"ended":{ended},"model":"sonnet-4","plan":{{"title":"خطة","done":2,"total":3}},"agents":[{{"id":"worker","status":"running"}}],"files":[{{"path":"src/main.rs"}}],"checks":[{{"kind":"test","ok":true,"summary":"6 passed","at":{updated}}}]}}"#
    )
}

fn app() -> App {
    let mut app = App::new(None, String::new(), Settings::default());
    app.settings_file = None;
    app.layout = Layout::Home;
    app.ops.tracked = vec!["session-1".into()];
    app.ops.generation = 4;
    app
}

#[test]
fn tracked_ops_files_choose_the_newest_snapshot_and_ignore_untracked_data() {
    let root = std::env::temp_dir().join(format!("dawsha-ops-{}", std::process::id()));
    if root.exists() {
        fs::remove_dir_all(&root).expect("the previous test folder is removed");
    }
    fs::create_dir_all(&root).expect("temporary ops folder is available");
    fs::write(
        root.join("old.json"),
        snapshot("session-1", 1_700_000_000, false),
    )
    .expect("old snapshot is written");
    fs::write(
        root.join("new.json"),
        snapshot("session-1", 1_800_000_000, true),
    )
    .expect("new snapshot is written");
    fs::write(
        root.join("other.json"),
        snapshot("not-tracked", 1_900_000_000, false),
    )
    .expect("untracked snapshot is written");
    fs::write(root.join("bad.json"), "not json").expect("invalid snapshot is written");
    let found = list_ops(std::slice::from_ref(&root), &["session-1".into()])
        .expect("ops folder can be read");
    assert_eq!(found.len(), 1);
    assert_eq!(found[0].updated_at, 1_800_000_000_000);
    assert!(found[0].ended);
    assert_eq!(found[0].running_agents, 1);
    assert_eq!(
        found[0].plan.as_ref().and_then(|plan| plan.0.as_deref()),
        Some("خطة")
    );
    fs::remove_dir_all(root).expect("temporary ops folder is removed");
}

#[test]
fn a_half_written_ops_file_keeps_its_last_good_window_snapshot() {
    let root = std::env::temp_dir().join(format!("dawsha-ops-cache-{}", std::process::id()));
    let _ = fs::remove_dir_all(&root);
    fs::create_dir_all(&root).expect("temporary ops folder is available");
    let file = root.join("session.json");
    fs::write(&file, snapshot("session-1", 1_700_000_000, false)).expect("good snapshot writes");
    let first = list_ops(std::slice::from_ref(&root), &["session-1".into()]).expect("first read");
    fs::write(&file, "{\"v\":1,").expect("partial snapshot writes");
    let last_good =
        list_ops(std::slice::from_ref(&root), &["session-1".into()]).expect("cached read");
    assert_eq!(last_good, first);
    let mut app = app();
    let _ = update(
        &mut app,
        Msg::OpsRead {
            generation: 4,
            result: Ok(last_good),
        },
    );
    let _view = dawsha_desktop::view::view(&app, window::Id::unique());
    assert_eq!(app.ops.snapshots, first);
    fs::remove_dir_all(root).expect("temporary ops folder is removed");
}

#[test]
fn late_ops_updates_are_ignored_and_current_snapshot_is_reachable_in_home() {
    let mut app = app();
    let current = OpsSnapshot {
        session_id: "session-1".into(),
        updated_at: 1_800_000_000_000,
        ended: false,
        model: Some("sonnet-4".into()),
        plan: Some((Some("خطة".into()), 1.0, 2.0)),
        running_agents: 1,
        files: vec!["src/main.rs".into()],
        latest_check: Some(("test".into(), true, Some("6 passed".into()))),
    };
    let _task = update(
        &mut app,
        Msg::OpsRead {
            generation: 3,
            result: Ok(vec![current.clone()]),
        },
    );
    assert!(app.ops.snapshots.is_empty());
    let _task = update(
        &mut app,
        Msg::OpsRead {
            generation: 4,
            result: Ok(vec![current]),
        },
    );
    assert_eq!(app.ops.snapshots.len(), 1);
    let _view = dawsha_desktop::view::view(&app, window::Id::unique());
}
