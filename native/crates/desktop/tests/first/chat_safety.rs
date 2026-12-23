//! The chat types for the person only into the question that was drawn, and never into an approval.

use dawsha_core::ids::SessionId;
use dawsha_core::message::Message;
use dawsha_core::snapshot::{Cursor, Snapshot};
use dawsha_desktop::app::{apply, look_at_chat_screen, update, App, DockMsg, Layout, Msg};
use dawsha_desktop::chat_compose::{gate, plan, read_ask, Gate, Pick};
use dawsha_desktop::settings::Settings;

const SESSION: SessionId = SessionId(1);

fn show(app: &mut App, lines: &[&str]) {
    apply(
        app,
        Message::Snapshot(Snapshot {
            session: SESSION,
            generation: 1,
            seq: 0,
            cols: 100,
            rows: lines.len() as u16,
            lines: lines.iter().map(|line| line.to_string()).collect(),
            styles: vec![],
            cursor: Cursor { row: 0, col: 0 },
        }),
    );
}

fn chat(lines: &[&str]) -> App {
    let mut app = App::new(None, String::new(), Settings::default());
    app.settings_file = None;
    apply(
        &mut app,
        Message::Info {
            session: SESSION,
            command: "claude".into(),
        },
    );
    show(&mut app, lines);
    let _ = update(&mut app, Msg::SetLayout(Layout::Chat));
    look_at_chat_screen(&mut app, 0);
    app.unsent.clear();
    app
}

fn typed(app: &App) -> bool {
    app.unsent
        .iter()
        .any(|message| matches!(message, Message::Input { .. }))
}

#[test]
fn an_answer_is_not_sent_into_a_different_question() {
    let mut app = chat(&[
        "Delete the old branch?",
        "❯ 1. Keep it",
        "  2. Delete it",
        "Enter to select · Esc to cancel",
    ]);
    let key = "Delete the old branch?|Keep it|Delete it".to_string();
    show(
        &mut app,
        &[
            "Delete every branch?",
            "❯ 1. Keep them",
            "  2. Delete them",
            "Enter to select · Esc to cancel",
        ],
    );
    let _ = update(&mut app, Msg::Dock(DockMsg::Answer(SESSION, key, 2)));
    assert!(!typed(&app));
}

#[test]
fn the_box_types_nothing_while_the_agent_asks_for_approval() {
    let mut app = chat(&[
        "Bash command",
        "rm -rf build",
        "Do you want to proceed?",
        "❯ 1. Yes",
        "  2. No, and tell Claude what to do differently (esc)",
    ]);
    app.chat.set_draft("carry on");
    let _ = update(&mut app, Msg::ChatSend);
    assert!(!typed(&app));
    assert_eq!(app.chat.draft, "carry on");
}

#[test]
fn a_typed_answer_gets_no_enter_once_another_question_shows() {
    let first =
        "Which name?\n❯ 1. Alpha\n  2. Beta\n  3. Type something\nEnter to select · Esc to cancel";
    let ask = read_ask(first).expect("a question");
    let pick = Pick {
        numbers: Vec::new(),
        other: "gamma".into(),
    };
    let steps = plan(&ask.questions, &[pick]);
    let enter = steps.last().expect("steps");
    let typed = first.replace("3. Type something", "3. gamma");
    let next =
        "Delete the branch?\n❯ 1. Keep\n  2. Delete\n  3. gamma\nEnter to select · Esc to cancel";
    assert_eq!(
        gate(enter, &ask.questions, true, &typed),
        Gate::Go(b"\r".to_vec())
    );
    assert_eq!(gate(enter, &ask.questions, true, first), Gate::Wait);
    assert_eq!(gate(enter, &ask.questions, true, next), Gate::Stop);
}

#[test]
fn taking_a_queued_message_back_keeps_what_is_typed() {
    let mut app = chat(&["> "]);
    app.chat.compose.queue(SESSION, "queued words".into(), None);
    let text = app.chat.compose.take_back(1, "typed words");
    assert_eq!(text.as_deref(), Some("queued words\n\ntyped words"));
    assert!(app.chat.compose.pending.is_empty());
}
