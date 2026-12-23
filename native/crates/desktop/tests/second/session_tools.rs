//! What an agent can do with its own plan, the person's to-dos and the checks: only from its own pane, never while off.

use dawsha_cli::{PaneCredential, Reply, Request};
use dawsha_core::ids::SessionId;
use dawsha_core::message::Message;
use dawsha_core::pane_token::PaneToken;
use dawsha_core::snapshot::{Cursor, Snapshot};
use dawsha_desktop::app::{apply, App};
use dawsha_desktop::cli::handle;
use dawsha_desktop::settings::Settings;
use serde_json::{json, Value};
use std::sync::mpsc;

fn snapshot(session: u64, lines: &[&str]) -> Snapshot {
    let mut lines: Vec<String> = lines.iter().map(|l| (*l).to_string()).collect();
    lines.resize(24, String::new());
    Snapshot {
        session: SessionId(session),
        generation: 1,
        seq: 0,
        cols: 80,
        rows: 24,
        lines,
        styles: Vec::new(),
        cursor: Cursor { row: 0, col: 0 },
    }
}

fn project(name: &str) -> String {
    format!(r"C:\dawsha-test-projects\{name}")
}

fn open_pane(app: &mut App, session: u64, command: &str, folder: &str) {
    let id = SessionId(session);
    let _ = apply(
        app,
        Message::Info {
            session: id,
            command: command.into(),
        },
    );
    let _ = apply(
        app,
        Message::Started {
            session: id,
            pid: 1,
            cwd: folder.into(),
            started_at: 7,
        },
    );
    let _ = apply(
        app,
        Message::PaneToken {
            session: id,
            token: PaneToken::new([session as u8; 32]),
        },
    );
    let _ = apply(app, Message::Snapshot(snapshot(session, &["ready", "> "])));
}

fn app() -> App {
    let settings = Settings {
        recent_folders: vec![project("shop")],
        ..Settings::default()
    };
    let mut app = App::new(None, String::new(), settings);
    open_pane(&mut app, 1, "claude", &project("shop"));
    open_pane(&mut app, 2, "codex", &project("shop"));
    app
}

fn ask(app: &mut App, pane: u64, secret_of: u64, args: &[&str]) -> Value {
    let (sender, receiver) = mpsc::channel::<Reply>();
    let request = Request {
        args: args.iter().map(|word| word.to_string()).collect(),
        cwd: project("shop"),
        tty: Some(false),
        pane: Some(PaneCredential {
            id: pane.to_string(),
            token: PaneToken::new([secret_of as u8; 32]).hex(),
        }),
    };
    let _task = handle(app, request, sender);
    let reply = receiver.try_recv().expect("a reply");
    serde_json::from_str(&reply.out).expect("JSON")
}

const STEPS: &str =
    r#"[{"text":"Read it","status":"completed"},{"text":"Fix it","status":"pending"}]"#;

#[test]
fn an_agent_changes_the_plan_of_its_own_pane_only() {
    let mut app = app();
    assert_eq!(
        ask(&mut app, 2, 1, &["plan", "set", STEPS])["ok"],
        json!(false)
    );
    assert!(app.todo_plans.is_empty());

    assert_eq!(
        ask(&mut app, 1, 1, &["plan", "set", STEPS])["ok"],
        json!(true)
    );
    let moved = ask(&mut app, 1, 1, &["plan", "step", "2", "in_progress"]);
    assert_eq!(moved["result"]["steps"][1]["status"], json!("in_progress"));
    assert_eq!(
        ask(&mut app, 1, 1, &["plan", "step", "3", "completed"])["ok"],
        json!(false)
    );
    assert_eq!(app.todo_plans[&SessionId(1)].len(), 2);
    assert!(!app.todo_plans.contains_key(&SessionId(2)));
}

#[test]
fn a_switch_turned_off_refuses_at_once_and_checks_need_the_persons_pick() {
    let mut app = app();
    assert_eq!(ask(&mut app, 1, 1, &["checks", "run"])["ok"], json!(false));
    assert!(app.turns.cards.is_empty());

    app.settings.session_tools.plan = false;
    app.settings.session_tools.checks = false;
    for args in [
        &["plan", "get"][..],
        &["plan", "set", STEPS],
        &["plan", "todos"],
        &["plan", "todo-add", "x"],
        &["checks", "get", "true"],
        &["checks", "run"],
    ] {
        assert_eq!(ask(&mut app, 1, 1, args)["ok"], json!(false), "{args:?}");
    }
    assert!(app.settings.home_todos.is_empty());
}
