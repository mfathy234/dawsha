//! One chat, several agents: what is held for another model reaches it once and only when it can take it, and closing or
//! restoring the chat touches its own agents alone.

use dawsha_core::ids::SessionId;
use dawsha_core::message::Message;
use dawsha_core::snapshot::{Cursor, Snapshot};
use dawsha_desktop::app::{apply, update, App, Layout, Msg, SwitchMsg};
use dawsha_desktop::chat_saved::{encode, load, Leg, Relay, Saved};
use dawsha_desktop::model_list::as_set;
use dawsha_desktop::pane::Kind;
use dawsha_desktop::settings::Settings;
use dawsha_models::Maker;

const CLAUDE: SessionId = SessionId(1);
const CODEX: SessionId = SessionId(2);
const OTHER: SessionId = SessionId(3);
const ASKING: [&str; 4] = [
    "Would you like to run the following command?",
    "  rm -rf build",
    "\u{203a} 1. Yes, proceed (y)",
    "  2. No (esc)",
];

fn show(app: &mut App, session: SessionId, lines: &[&str]) {
    apply(
        app,
        Message::Snapshot(Snapshot {
            session,
            generation: 1,
            seq: 0,
            cols: 80,
            rows: 8,
            lines: lines.iter().map(|line| line.to_string()).collect(),
            styles: vec![],
            cursor: Cursor { row: 0, col: 0 },
        }),
    );
}

/// A chat that Claude answers now and Codex was in before, beside an unrelated session.
fn chat_of_two() -> App {
    let mut app = App::new(None, String::new(), Settings::default());
    app.settings_file = None;
    app.settings.confirm_close = false;
    for (session, command) in [(CLAUDE, "claude"), (CODEX, "codex"), (OTHER, "claude")] {
        apply(
            &mut app,
            Message::Info {
                session,
                command: command.into(),
            },
        );
        show(&mut app, session, &["> "]);
    }
    app.focused = 0;
    let _ = update(&mut app, Msg::SetLayout(Layout::Chat));
    app.chat.switch(CODEX, Kind::Codex, 0, "Codex".into(), None);
    app.chat
        .switch(CLAUDE, Kind::Claude, 0, "Claude".into(), None);
    app.unsent.clear();
    app
}

fn typed(app: &App, session: SessionId, words: &str) -> usize {
    app.unsent
        .iter()
        .filter(|message| match message {
            Message::Input { session: to, bytes } => {
                *to == session && String::from_utf8_lossy(bytes).contains(words)
            }
            Message::PasteText { session: to, text } => *to == session && text.contains(words),
            _ => false,
        })
        .count()
}

fn send_to_codex(app: &mut App) {
    let choose = SwitchMsg::Choose(as_set(Maker::Codex));
    let _ = update(app, Msg::Switch(choose));
    let _ = update(app, Msg::ChatDraft("lock the card".into()));
    let _ = update(app, Msg::ChatSend);
}

#[test]
fn a_held_message_reaches_the_chosen_agent_once() {
    let mut app = chat_of_two();
    send_to_codex(&mut app);
    let request = app.chat.switch_request;
    let read = dawsha_desktop::chat_log::read_log(None, None, None).expect("an empty log reads");
    let _ = update(
        &mut app,
        Msg::ChatSwitched(CODEX, request, Ok(read.clone())),
    );
    let _ = update(&mut app, Msg::ChatSwitched(CODEX, request, Ok(read)));
    assert_eq!(typed(&app, CODEX, "lock the card"), 1);
    assert_eq!(typed(&app, CLAUDE, "lock the card"), 0);
}

#[test]
fn nothing_is_typed_while_the_chosen_agent_shows_a_question() {
    let mut app = chat_of_two();
    show(&mut app, CODEX, &ASKING);
    send_to_codex(&mut app);
    assert_eq!(typed(&app, CODEX, "lock the card"), 0);
    assert_eq!(typed(&app, CLAUDE, "lock the card"), 0);
    let held = app.chat.next.as_ref().map(|next| next.draft.as_str());
    assert_eq!(held, Some("lock the card"));
}

#[test]
fn closing_a_chat_ends_its_own_agents_and_no_other() {
    let mut app = chat_of_two();
    let _ = update(&mut app, Msg::ChatDraft(String::new()));
    let at = app
        .panes
        .iter()
        .position(|pane| pane.snapshot.session == CLAUDE)
        .expect("the chat's pane");
    let _ = update(&mut app, Msg::AskClose(at));
    let mut ended: Vec<u64> = app
        .unsent
        .iter()
        .filter_map(|message| match message {
            Message::Kill { session } => Some(session.0),
            _ => None,
        })
        .collect();
    ended.sort_unstable();
    assert_eq!(ended, vec![CLAUDE.0, CODEX.0]);
    let left: Vec<SessionId> = app.panes.iter().map(|p| p.snapshot.session).collect();
    assert_eq!(left, vec![OTHER]);
}

#[test]
fn a_saved_chat_comes_back_with_the_same_agents() {
    let leg = |agent: &str, conversation: &str, model: &str| Leg {
        agent: agent.into(),
        conversation: conversation.into(),
        folder: "C:/work/shop".into(),
        part: Some(1),
        divider: Some("joined".into()),
        seen: 2,
        model: Some([agent.into(), model.into(), model.into()]),
        shown: Some("Haiku 5.5".into()),
    };
    let saved = Saved {
        last: vec![(
            "C:/work/shop".into(),
            ["codex".into(), "astra".into(), "Astra".into()],
        )],
        relays: vec![Relay {
            id: "session-1".into(),
            legs: vec![leg("claude", "a", "opus"), leg("codex", "b", "astra")],
            title: Some("Loyalty card".into()),
        }],
        boxes: Vec::new(),
    };
    let file = std::env::temp_dir().join(format!("dawsha-chats-{}.json", std::process::id()));
    std::fs::write(&file, encode(&saved)).expect("a temp file");
    let read = load(&file);
    let _ = std::fs::remove_file(&file);
    assert_eq!(read, Some(saved));
}

#[test]
fn another_model_of_an_agent_that_never_said_its_own_is_not_ignored() {
    use dawsha_desktop::model_list::must_change;
    let mut wanted = as_set(Maker::Codex);
    wanted.id = "gpt-6-luna".into();
    assert!(must_change(&wanted, &as_set(Maker::Codex)));
    assert!(!must_change(&as_set(Maker::Codex), &wanted));
}

/// Claude's own `/model` also changes what every new session starts with.
#[test]
fn picking_another_claude_model_never_changes_the_default() {
    let mut app = chat_of_two();
    let mut wanted = as_set(Maker::Claude);
    wanted.id = "haiku".into();
    wanted.name = "Haiku".into();
    let _ = update(&mut app, Msg::Switch(SwitchMsg::Choose(wanted)));
    let _ = update(&mut app, Msg::ChatDraft("lock the card".into()));
    let _ = update(&mut app, Msg::ChatSend);
    let _ = update(&mut app, Msg::Tick);
    assert_eq!(typed(&app, CLAUDE, "/model"), 0);
    assert_eq!(typed(&app, CLAUDE, "lock the card"), 0);
}

#[test]
fn a_named_model_that_already_answers_gets_the_message_and_not_the_chosen_one() {
    let mut app = chat_of_two();
    let haiku = dawsha_models::claude()
        .into_iter()
        .find(|model| model.id == "haiku")
        .expect("Haiku is listed");
    let running = dawsha_desktop::model_list::Choice {
        model: haiku,
        effort: None,
    };
    app.chat.running.insert(CLAUDE, running);
    let _ = update(
        &mut app,
        Msg::Switch(SwitchMsg::Choose(as_set(Maker::Codex))),
    );
    let _ = update(&mut app, Msg::ChatDraft("@haiku now fix it".into()));
    let _ = update(&mut app, Msg::ChatSend);
    assert_eq!(typed(&app, CLAUDE, "now fix it"), 1);
    assert!(app.chat.next.is_none());
}

#[test]
fn a_message_for_another_model_never_joins_the_one_that_waits() {
    let mut app = chat_of_two();
    show(&mut app, CODEX, &ASKING);
    send_to_codex(&mut app);
    let _ = update(&mut app, Msg::ChatDraft("@haiku and the typo".into()));
    let _ = update(&mut app, Msg::ChatSend);
    let held = app.chat.next.as_ref().map(|next| next.draft.as_str());
    assert_eq!(held, Some("lock the card"));
    assert_eq!(app.chat.draft, "@haiku and the typo");
}
