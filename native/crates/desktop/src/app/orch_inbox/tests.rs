//! Fake panes, runs and a temp folder only.

use super::*;
use crate::app::factory_agents;
use crate::settings::Settings;
use serde_json::{json, Value};
use std::sync::mpsc;

fn app_with(project: &str) -> App {
    let mut settings = Settings::default();
    settings.recent_folders = vec![project.to_owned()];
    settings.factory_tools = settings.factory_tools.with_project(project, true);
    let mut app = App::new(None, String::new(), settings);
    let session = SessionId(1);
    for message in [
        dawsha_core::message::Message::Info {
            session,
            command: "claude".into(),
        },
        dawsha_core::message::Message::Started {
            session,
            pid: 1,
            cwd: project.to_owned(),
            started_at: 7,
        },
        dawsha_core::message::Message::Snapshot(dawsha_core::snapshot::Snapshot {
            session,
            generation: 1,
            seq: 0,
            cols: 80,
            rows: 24,
            lines: vec![String::new(); 24],
            styles: Vec::new(),
            cursor: dawsha_core::snapshot::Cursor { row: 0, col: 0 },
        }),
    ] {
        let _ = crate::app::apply(&mut app, message);
    }
    app
}

fn call(app: &mut App, tool: &str, input: Value) -> Value {
    let (sender, receiver) = mpsc::channel();
    let text = input.to_string();
    let words = [tool, text.as_str()];
    let _ = factory_agents::request(app, &words, SessionId(1), "claude", &sender);
    serde_json::from_str(&receiver.recv().expect("reply").out).expect("json")
}

#[test]
fn an_agent_adds_to_its_own_project_only_up_to_the_limit_and_starts_nothing() {
    let project = std::env::temp_dir().join("dawsha-factory-shop");
    let project = project.display().to_string();
    let mut app = app_with(&project);
    let draft = call(
        &mut app,
        "run_draft",
        json!({ "goal": "Stamp once\nper order" }),
    );
    assert_eq!(draft["ok"], true);
    assert!(app.orchestrator.runs.is_empty());
    for n in 1..SESSION_LIMIT {
        let added = call(&mut app, "inbox_add", json!({ "title": n.to_string() }));
        assert_eq!(added["ok"], true);
    }
    let over = call(&mut app, "inbox_add", json!({ "title": "one more" }));
    assert_eq!(over["ok"], false);
    assert!(app.inbox_held.added.iter().all(|a| a.project == project));
    let listed = call(&mut app, "inbox_list", json!({}));
    let items = listed["result"]["items"].as_array().expect("items");
    assert_eq!(items.len(), SESSION_LIMIT as usize);
    assert_eq!(items.last().expect("draft")["place"], "waiting draft");

    app.settings.factory_tools = app.settings.factory_tools.with_project(&project, false);
    assert_eq!(call(&mut app, "inbox_list", json!({}))["ok"], false);
}

const SESSION_LIMIT: u32 = crate::inbox_store::SESSION_MAX;

#[test]
fn a_tick_keeps_its_key_between_reads_and_goes_when_the_item_does() {
    let project = std::env::temp_dir().join("dawsha-factory-keys");
    let mut app = app_with(&project.display().to_string());
    let _ = call(&mut app, "inbox_add", json!({ "title": "look" }));
    let _ = collect(&mut app);
    let first = app.inbox.items[0].key.clone();
    let _ = update(&mut app, InboxMsg::Pick(first.clone()));
    changed(&mut app);
    assert_eq!(app.inbox.items[0].key, first);
    app.delivery.loading = false;
    changed(&mut app);
    assert!(app.inbox.picked.contains(&first));
    let _ = update(&mut app, InboxMsg::Remove(first));
    assert!(app.inbox.items.is_empty());
}
