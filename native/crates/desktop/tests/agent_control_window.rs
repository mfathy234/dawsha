//! `dawsha agent` against the window: who may ask, what is asked of the person, and what reaches the other pane.

use dawsha_cli::{PaneCredential, Reply, Request};
use dawsha_core::ids::SessionId;
use dawsha_core::message::Message;
use dawsha_core::pane_token::PaneToken;
use dawsha_core::snapshot::{Cursor, Snapshot};
use dawsha_desktop::agent_control::approvals::Decision;
use dawsha_desktop::app::{agent_step, apply, update, AgentMsg, App, Msg};
use dawsha_desktop::cli::handle;
use dawsha_desktop::settings::Settings;
use serde_json::{json, Value};
use std::sync::mpsc::{self, Receiver};
use std::time::{Duration, Instant};

const CALLER: u64 = 1;
const TARGET: u64 = 2;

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
    let mut settings = Settings {
        recent_folders: vec![project("shop"), project("متجر")],
        ..Settings::default()
    };
    settings.agent_status.control = true;
    let mut app = App::new(None, String::new(), settings);
    app.notification_folder = None;
    open_pane(&mut app, CALLER, "claude", &project("shop"));
    open_pane(&mut app, TARGET, "codex", &project("shop"));
    app.unsent.clear();
    app
}

fn send(app: &mut App, pane: u64, token: &str, args: &[&str]) -> Receiver<Reply> {
    let (sender, receiver) = mpsc::channel();
    let request = Request {
        args: std::iter::once("agent")
            .chain(args.iter().copied())
            .map(String::from)
            .collect(),
        cwd: project("shop"),
        tty: Some(false),
        pane: Some(PaneCredential {
            id: pane.to_string(),
            token: token.into(),
        }),
    };
    let _task = handle(app, request, sender);
    receiver
}

fn ask(app: &mut App, args: &[&str]) -> Receiver<Reply> {
    let token = PaneToken::new([CALLER as u8; 32]).hex();
    send(app, CALLER, &token, args)
}

fn envelope(receiver: &Receiver<Reply>) -> Value {
    let reply = receiver.try_recv().expect("a reply");
    serde_json::from_str(&reply.out).expect("JSON")
}

fn code(receiver: &Receiver<Reply>) -> String {
    envelope(receiver)["error"]["code"]
        .as_str()
        .unwrap_or_default()
        .to_string()
}

fn inputs(app: &App) -> Vec<Vec<u8>> {
    app.unsent
        .iter()
        .filter_map(|message| match message {
            Message::Input {
                session: SessionId(TARGET),
                bytes,
            } => Some(bytes.clone()),
            Message::PasteText {
                session: SessionId(TARGET),
                text,
            } => Some(text.clone().into_bytes()),
            _ => None,
        })
        .collect()
}

fn pending(app: &App) -> u64 {
    app.control.broker.pending().first().expect("a question").0
}

#[test]
fn control_off_refuses_everything() {
    let mut app = app();
    app.settings.agent_status.control = false;
    let reply = ask(&mut app, &["list"]);
    assert_eq!(code(&reply), "agent_control_off");
}

#[test]
fn a_wrong_secret_and_a_pane_without_one_are_refused() {
    let mut app = app();
    let reply = send(&mut app, CALLER, &"0".repeat(64), &["list"]);
    assert_eq!(code(&reply), "unauthorized");

    let _ = apply(
        &mut app,
        Message::Info {
            session: SessionId(9),
            command: "claude".into(),
        },
    );
    let reply = send(&mut app, 9, "", &["list"]);
    let message = envelope(&reply)["error"]["message"].to_string();
    assert!(
        message.contains("older Dawsha session supervisor"),
        "{message}"
    );
}

#[test]
fn an_agent_that_is_not_allowed_is_refused() {
    let mut app = app();
    app.settings.agent_status.claude = false;
    let reply = ask(&mut app, &["list"]);
    assert_eq!(code(&reply), "agent_not_allowed");
}

#[test]
fn list_names_every_agent_and_marks_the_caller() {
    let mut app = app();
    open_pane(&mut app, 3, "cmd.exe", &project("shop"));
    let reply = ask(&mut app, &["list"]);
    let result = envelope(&reply)["result"].clone();
    let list = result.as_array().expect("sessions");
    assert_eq!(list.len(), 2);
    assert_eq!(list[0]["self"], json!(true));
    assert_eq!(list[1]["agent"], json!("codex"));
}

#[test]
fn a_prompt_is_asked_typed_and_then_entered() {
    let mut app = app();
    let reply = ask(&mut app, &["prompt", "2", "run the tests"]);
    assert!(reply.try_recv().is_err());
    assert!(inputs(&app).is_empty());

    let request = pending(&app);
    let _ = update(
        &mut app,
        Msg::Agent(AgentMsg::Decide(request, Decision::Once)),
    );
    assert_eq!(inputs(&app).len(), 1);

    let _ = agent_step(&mut app, Instant::now() + Duration::from_secs(1));
    assert_eq!(inputs(&app).last().map(Vec::as_slice), Some(&b"\r"[..]));
}

#[test]
fn a_denied_prompt_types_nothing() {
    let mut app = app();
    let reply = ask(&mut app, &["prompt", "2", "run the tests"]);
    let request = pending(&app);
    let _ = update(
        &mut app,
        Msg::Agent(AgentMsg::Decide(request, Decision::Deny)),
    );
    assert_eq!(code(&reply), "approval_denied");
    assert!(inputs(&app).is_empty());
}

#[test]
fn a_prompt_never_reaches_a_permission_question() {
    let mut app = app();
    app.settings.agent_status.ask_prompt = false;
    let screen = [
        "Would you like to run the following command?",
        "  1. Yes",
        "  2. No",
        "Press enter to confirm or esc to cancel",
    ];
    let _ = apply(&mut app, Message::Snapshot(snapshot(TARGET, &screen)));
    let reply = ask(&mut app, &["prompt", "2", "yes"]);
    assert_eq!(code(&reply), "agent_blocked");
    assert!(inputs(&app).is_empty());
}

#[test]
fn shells_and_the_caller_are_not_targets() {
    let mut app = app();
    open_pane(&mut app, 3, "cmd.exe", &project("shop"));
    assert_eq!(code(&ask(&mut app, &["prompt", "1", "hi"])), "bad_args");
    assert_eq!(code(&ask(&mut app, &["prompt", "3", "hi"])), "bad_args");
    assert_eq!(code(&ask(&mut app, &["read", "3"])), "not_found");
    assert_eq!(
        code(&ask(&mut app, &["wait", "99", "--until", "idle"])),
        "not_found"
    );
}

#[test]
fn reading_another_project_asks_and_the_answer_carries_no_secret() {
    let mut app = app();
    open_pane(&mut app, 4, "codex", &project("متجر"));
    let secret = PaneToken::new([4; 32]).hex();
    let reply = ask(&mut app, &["read", "4"]);
    assert!(reply.try_recv().is_err());
    let request = pending(&app);
    let _ = update(
        &mut app,
        Msg::Agent(AgentMsg::Decide(request, Decision::Once)),
    );
    let asked = app.unsent.iter().find_map(|message| match message {
        Message::ReadTail { request, .. } => Some(*request),
        _ => None,
    });
    let text = format!("the token is {secret}");
    let _ = apply(
        &mut app,
        Message::Tail {
            request: asked.expect("a tail request"),
            text,
        },
    );
    let _ = agent_step(&mut app, Instant::now());
    let out = reply.try_recv().expect("a reply").out;
    assert!(
        out.contains("[hidden]"),
        "{}",
        out.replace(&secret, "<secret>")
    );
    assert!(!out.contains(&secret));
}

#[test]
fn only_the_opener_closes_a_pane() {
    let mut app = app();
    assert_eq!(code(&ask(&mut app, &["close", "2"])), "not_opened_by_you");
}

#[test]
fn an_opened_pane_is_placed_beside_the_caller_and_can_be_closed_by_it() {
    let mut app = app();
    app.settings.agent_status.ask_open = false;
    let folder = std::env::temp_dir().join(format!("dawsha-agent-open-{}", std::process::id()));
    std::fs::create_dir_all(&folder).expect("a project folder");
    let folder = folder.to_string_lossy().into_owned();
    app.settings.recent_folders.push(folder.clone());
    let reply = ask(
        &mut app,
        &[
            "start",
            "codex",
            "--cwd",
            &folder,
            "--no-focus",
            "--name",
            "Tests",
        ],
    );
    let _ = update(
        &mut app,
        Msg::Agent(AgentMsg::Folder(1, Ok(folder.clone()))),
    );
    let command = app
        .unsent
        .iter()
        .find_map(|message| match message {
            Message::Spawn { program, args, .. } => Some(format!("{program} {}", args.join(" "))),
            _ => None,
        })
        .expect("a start");
    open_pane(&mut app, 5, &command, &folder);
    assert_eq!(app.panes[1].snapshot.session, SessionId(5));
    assert!(app.control.notice.is_some());

    let _ = agent_step(&mut app, Instant::now() + Duration::from_secs(5));
    let started = envelope(&reply);
    assert_eq!(started["result"]["id"], json!("5"), "{started}");
    let closed = ask(&mut app, &["close", "5"]);
    assert_eq!(envelope(&closed)["ok"], json!(true));
}

#[test]
fn new_agent_panes_get_the_mission_tools_only_while_access_is_on() {
    let spawned = |on: bool| {
        let mut app = app();
        app.settings.mission_agent_access = on;
        app.mcp_entry = Some(dawsha_desktop::mcp_attach::McpEntry {
            program: r"C:\Dawsha\dawsha.exe".into(),
            claude_config: r"C:\Dawsha\missions-mcp.json".into(),
        });
        let _ = update(&mut app, Msg::Start(1));
        app.unsent.iter().any(|message| {
            matches!(message, Message::Spawn { args, .. } if args.iter().any(|a| a.starts_with("--mcp-config=")))
        })
    };
    assert!(spawned(true));
    assert!(!spawned(false));
}

#[test]
fn the_skill_is_printed_and_starts_are_limited_per_pane() {
    let mut app = app();
    let skill = envelope(&ask(&mut app, &["skill"]));
    assert!(skill["result"]
        .as_str()
        .is_some_and(|text| text.contains("name: dawsha")));

    for _ in 0..5 {
        let _ = ask(&mut app, &["start", "codex"]);
    }
    assert_eq!(code(&ask(&mut app, &["start", "codex"])), "rate_limited");
}

#[test]
fn an_approval_answered_after_a_later_one_does_not_pass_the_limit_of_panes() {
    let mut app = app();
    for session in 10..17 {
        open_pane(&mut app, session, "claude", &project("shop"));
        app.settings.agent_opened.insert(
            format!("{session}:7"),
            dawsha_desktop::settings::AgentOpened {
                by: TARGET.to_string(),
                agent: "codex".into(),
                name: "Codex".into(),
            },
        );
    }
    let replies = [
        ask(&mut app, &["start", "claude"]),
        ask(&mut app, &["start", "codex"]),
    ];
    for (id, _) in replies.iter().enumerate() {
        let _ = update(
            &mut app,
            Msg::Agent(AgentMsg::Folder(id as u64 + 1, Ok(project("shop")))),
        );
    }
    let asked: Vec<u64> = app.control.broker.pending().iter().map(|p| p.0).collect();
    assert_eq!(asked.len(), 2);
    for request in asked.into_iter().rev() {
        let _ = update(
            &mut app,
            Msg::Agent(AgentMsg::Decide(request, Decision::Once)),
        );
    }
    let spawned = app
        .unsent
        .iter()
        .filter(|m| matches!(m, Message::Spawn { .. }))
        .count();
    assert_eq!(spawned, 1);
    assert_eq!(code(&replies[0]), "agent_limit");
}

#[test]
fn a_read_is_noted_only_when_it_happens() {
    let mut app = app();
    app.notification_folder =
        Some(std::env::temp_dir().join(format!("dawsha-read-note-{}", std::process::id())));
    open_pane(&mut app, 3, "codex", &project("متجر"));
    let token = PaneToken::new([CALLER as u8; 32]).hex();
    let asked = |app: &mut App| {
        let (sender, receiver) = mpsc::channel();
        let request = Request {
            args: ["agent", "read", "3"].map(String::from).to_vec(),
            cwd: project("shop"),
            tty: Some(false),
            pane: Some(PaneCredential {
                id: CALLER.to_string(),
                token: token.clone(),
            }),
        };
        (handle(app, request, sender), receiver)
    };
    let (task, _reply) = asked(&mut app);
    assert_eq!(task.units(), 1, "only the question is noted");
    let request = pending(&app);
    let denied = update(
        &mut app,
        Msg::Agent(AgentMsg::Decide(request, Decision::Deny)),
    );
    assert_eq!(denied.units(), 0, "nothing was read");

    let (_task, _reply) = asked(&mut app);
    let request = pending(&app);
    let allowed = update(
        &mut app,
        Msg::Agent(AgentMsg::Decide(request, Decision::Once)),
    );
    assert_eq!(allowed.units(), 1, "the read is noted");
}

#[test]
fn a_prompt_of_several_lines_is_handed_over_as_a_paste() {
    let mut app = app();
    let _reply = ask(&mut app, &["prompt", "2", "first\nsecond"]);
    let request = pending(&app);
    let _ = update(
        &mut app,
        Msg::Agent(AgentMsg::Decide(request, Decision::Once)),
    );
    assert!(app.unsent.iter().any(|message| matches!(
        message,
        Message::PasteText { session: SessionId(TARGET), text } if text == "first\nsecond"
    )));
}

#[test]
fn a_tab_restarted_for_another_account_gets_a_new_secret_and_the_old_one_stops() {
    let mut app = app();
    let old = PaneToken::new([CALLER as u8; 32]).hex();
    let _ = apply(
        &mut app,
        Message::Exit {
            session: SessionId(CALLER),
            code: Some(0),
        },
    );
    app.panel
        .accounts
        .resume_failed
        .push(dawsha_desktop::panel::FailedResume {
            old: SessionId(CALLER),
            cwd: project("shop"),
            conversation: None,
            args: Vec::new(),
            reason: "test".into(),
        });
    let _ = update(&mut app, Msg::RetryAccountResume);
    let command = app
        .unsent
        .iter()
        .find_map(|message| match message {
            Message::Spawn { program, args, .. } => Some(format!("{program} {}", args.join(" "))),
            _ => None,
        })
        .expect("a restart");
    open_pane(&mut app, 4, &command, &project("shop"));
    assert_eq!(
        app.panes.len(),
        2,
        "the new session takes the old one's place"
    );

    let fresh = PaneToken::new([4; 32]).hex();
    assert_eq!(
        envelope(&send(&mut app, 4, &fresh, &["list"]))["ok"],
        json!(true)
    );
    let stale = send(&mut app, CALLER, &old, &["list"]);
    assert_eq!(code(&stale), "unauthorized");
    let crossed = send(&mut app, 4, &old, &["list"]);
    assert_eq!(code(&crossed), "unauthorized");
}
