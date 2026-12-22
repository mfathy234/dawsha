//! The Chat view's model without a window: the thread's rows, handover turns, the composer's bytes to the active agent, the
//! slash suggestions, the read-only rule and the view's layout.
use dawsha_chat::commands::Command;
use dawsha_chat::Turn;
use dawsha_core::ids::SessionId;
use dawsha_core::message::Message;
use dawsha_core::snapshot::{Cursor, Snapshot};
use dawsha_desktop::app::{apply, update, App, Layout, Msg};
use dawsha_desktop::chat::{
    composer_bytes, fuzzy_score, handovers_in, is_handover, part_of, skill_commands, submit_delay,
    suggestions, ChatState, RowKind, RELAY_MARK, ROWS_MAX,
};
use dawsha_desktop::chat_handover::catch_up_handover;
use dawsha_desktop::pane::Kind;
use dawsha_desktop::settings::Settings;
use dawsha_skills::SkillEntry;
use std::path::PathBuf;
use std::time::Duration;

const FIRST: SessionId = SessionId(1);
const SECOND: SessionId = SessionId(2);

fn turn(role: &str, text: &str) -> Turn {
    Turn {
        role: role.into(),
        text: text.into(),
    }
}

fn texts(turns: &[Turn]) -> Vec<&str> {
    turns.iter().map(|turn| turn.text.as_str()).collect()
}

fn command(name: &str, scope: &str) -> Command {
    Command {
        name: name.into(),
        description: format!("{name} description"),
        scope: scope.into(),
    }
}

fn snap(id: u64, lines: &[&str]) -> Snapshot {
    Snapshot {
        session: SessionId(id),
        generation: 1,
        seq: 0,
        cols: 20,
        rows: 4,
        lines: lines
            .iter()
            .map(|l| l.to_string())
            .chain(std::iter::repeat(String::new()))
            .take(4)
            .collect(),
        styles: vec![],
        cursor: Cursor { row: 0, col: 0 },
    }
}

fn app_with(sessions: &[(u64, &str)]) -> App {
    let mut app = App::new(None, String::new(), Settings::default());
    app.settings_file = None;
    for (id, command) in sessions {
        apply(
            &mut app,
            Message::Info {
                session: SessionId(*id),
                command: command.to_string(),
            },
        );
        apply(&mut app, Message::Snapshot(snap(*id, &["hello"])));
    }
    app.unsent.clear();
    app
}

#[test]
fn turns_become_rows_named_by_their_writer() {
    let mut chat = ChatState::default();
    chat.start(FIRST, Kind::Claude);
    chat.apply_read(
        FIRST,
        vec![
            turn("user", "fix it"),
            turn("tool", "cargo test"),
            turn("assistant", "Done."),
        ],
        None,
    );
    let rows = chat.rows();
    assert_eq!(rows.len(), 3);
    assert_eq!((rows[0].kind, rows[0].who.as_str()), (RowKind::User, "You"));
    assert_eq!(
        (rows[1].kind, rows[1].who.as_str()),
        (RowKind::Tool, "Tool")
    );
    assert_eq!(
        (rows[2].kind, rows[2].who.as_str(), rows[2].text.as_str()),
        (RowKind::Reply, "Claude Code", "Done.")
    );
}

#[test]
fn a_switch_adds_a_divider_and_the_new_agent_answers_below_it() {
    let mut chat = ChatState::default();
    chat.start(FIRST, Kind::Claude);
    chat.apply_read(
        FIRST,
        vec![turn("user", "plan"), turn("assistant", "Plan ready.")],
        None,
    );
    chat.switch(SECOND, Kind::Codex, 0, "Switched to Codex".into());
    chat.apply_read(SECOND, vec![turn("assistant", "Codex here")], None);
    let rows = chat.rows();
    let kinds: Vec<RowKind> = rows.iter().map(|row| row.kind).collect();
    assert_eq!(
        kinds,
        [
            RowKind::User,
            RowKind::Reply,
            RowKind::Divider,
            RowKind::Reply
        ]
    );
    assert_eq!(rows[3].who, "Codex");
    assert_eq!(chat.active_session(), Some(SECOND));
}

#[test]
fn a_chat_shows_at_most_the_newest_rows() {
    let mut chat = ChatState::default();
    chat.start(FIRST, Kind::Claude);
    let turns: Vec<Turn> = (0..ROWS_MAX + 50)
        .map(|n| turn("user", &format!("message {n}")))
        .collect();
    chat.apply_read(FIRST, turns, None);
    let shown = chat.visible_rows();
    assert_eq!(shown.len(), ROWS_MAX);
    assert_eq!(
        shown.last().map(|row| row.text.as_str()),
        Some("message 349")
    );
}

#[test]
fn only_the_active_agent_takes_messages() {
    let mut chat = ChatState::default();
    chat.start(FIRST, Kind::Claude);
    chat.switch(SECOND, Kind::Codex, 0, String::new());
    assert!(chat.writable(SECOND));
    assert!(!chat.writable(FIRST));
    assert!(!chat.writable(SessionId(3)));
}

#[test]
fn the_composer_sends_its_text_to_the_active_agent_only() {
    let mut app = app_with(&[(1, "cmd.exe /k claude"), (2, "codex")]);
    app.chat.start(SECOND, Kind::Codex);
    app.chat.draft = "  add a test\nplease  ".into();
    let _ = update(&mut app, Msg::ChatSend);
    assert_eq!(app.unsent.len(), 1);
    match app.unsent.as_slice() {
        [Message::Input { session, bytes }] => {
            assert_eq!(*session, SECOND);
            assert_eq!(bytes.as_slice(), b"add a test please");
        }
        other => panic!("unexpected messages: {other:?}"),
    }
    assert!(app.chat.draft.is_empty());
}

#[test]
fn an_empty_composer_sends_nothing() {
    let mut app = app_with(&[(1, "cmd.exe /k claude")]);
    app.chat.start(FIRST, Kind::Claude);
    app.chat.draft = " \n\t ".into();
    let _ = update(&mut app, Msg::ChatSend);
    assert!(app.unsent.is_empty());
}

#[test]
fn composer_bytes_keep_arabic_and_drop_control_characters() {
    assert_eq!(composer_bytes(""), None);
    assert_eq!(composer_bytes("  \n\r\n "), None);
    assert_eq!(
        composer_bytes("مرحبا\nبالعالم").unwrap_or_default(),
        "مرحبا بالعالم".as_bytes()
    );
    assert_eq!(composer_bytes("a\u{7}b").unwrap_or_default(), b"ab");
}

#[test]
fn the_enter_key_waits_as_long_as_each_agent_needs() {
    assert_eq!(submit_delay(Kind::Codex), Duration::from_millis(200));
    assert_eq!(submit_delay(Kind::Antigravity), Duration::from_millis(100));
    assert_eq!(submit_delay(Kind::Claude), Duration::from_millis(40));
}

#[test]
fn slash_suggestions_match_what_is_typed_after_the_slash() {
    let commands = vec![
        command("compact", "built-in"),
        command("review", "built-in"),
        command("resume", "built-in"),
        command("release-notes", "project"),
    ];
    let names = |draft: &str| -> Vec<String> {
        suggestions(draft, &commands)
            .into_iter()
            .map(|command| command.name)
            .collect()
    };
    assert_eq!(names("/re"), ["review", "resume", "release-notes"]);
    assert_eq!(names("/RE"), ["review", "resume", "release-notes"]);
    assert_eq!(names("/mp"), ["compact"]);
    assert_eq!(names("/cmpt"), ["compact"]);
    assert_eq!(names("/").len(), 4);
    assert!(names("hello").is_empty());
    assert!(names("/re view").is_empty());
    assert!(names("/zzz").is_empty());
}

#[test]
fn fuzzy_score_ranks_prefixes_above_substrings_above_letters() {
    let prefix = fuzzy_score("rev", "review");
    let substring = fuzzy_score("iew", "review");
    let letters = fuzzy_score("rw", "review");
    assert!(prefix > substring && substring > letters);
    assert_eq!(fuzzy_score("xq", "review"), None);
    assert!(fuzzy_score("", "review").is_some());
}

#[test]
fn claude_offers_skills_and_shared_skills_as_commands_only() {
    let entry = |name: &str, kind: &str, scope: &str| SkillEntry {
        id: name.into(),
        name: name.into(),
        kind: kind.into(),
        agent: "claude".into(),
        scope: scope.into(),
        path: PathBuf::from(name),
        project: None,
        description: Some(format!("{name} skill")),
        linked: false,
        link_target: None,
    };
    let commands = skill_commands(&[
        entry("deploy", "skill", "user"),
        entry("shared-tool", "skill", "shared"),
        entry("reviewer", "agent", "user"),
    ]);
    let names: Vec<(&str, &str)> = commands
        .iter()
        .map(|command| (command.name.as_str(), command.scope.as_str()))
        .collect();
    assert_eq!(names, [("deploy", "skill"), ("shared-tool", "skill")]);
    assert_eq!(commands[0].description, "deploy skill");
}

#[test]
fn a_log_is_cut_at_the_handover_texts() {
    let log = vec![
        turn("user", "first"),
        turn("assistant", "a1"),
        turn("user", &format!("{RELAY_MARK} You are joining a chat.")),
        turn("assistant", "a2"),
        turn("user", "second"),
    ];
    assert!(is_handover(&log[2]));
    assert!(!is_handover(&log[0]));
    assert_eq!(handovers_in(&log), 1);
    assert_eq!(texts(&part_of(&log, Some(0))), ["first", "a1"]);
    assert_eq!(texts(&part_of(&log, Some(1))), ["a2", "second"]);
    assert_eq!(texts(&part_of(&log, None)), ["first", "a1", "a2", "second"]);
}

#[test]
fn a_returning_agent_is_caught_up_on_the_turns_it_missed() {
    let mut chat = ChatState::default();
    chat.start(FIRST, Kind::Claude);
    chat.apply_read(
        FIRST,
        vec![turn("user", "one"), turn("assistant", "a")],
        None,
    );
    chat.switch(SECOND, Kind::Codex, 0, "to codex".into());
    chat.apply_read(
        SECOND,
        vec![turn("user", "two"), turn("assistant", "b")],
        None,
    );
    let missed = chat.missed_rows(FIRST).unwrap_or_default();
    assert_eq!(
        missed
            .iter()
            .map(|row| row.text.as_str())
            .collect::<Vec<_>>(),
        ["two", "b"]
    );
    let handover = catch_up_handover(&missed, &["Codex".to_string()]);
    assert!(handover
        .text
        .contains("While you were away Codex handled 1 turn, so your own memory"));
    assert!(handover.text.contains("User: two"));
    assert!(handover.text.contains("Codex: b"));
    assert!(!handover.text.contains("User: one"));
}

#[test]
fn an_agent_that_never_joined_has_no_catch_up() {
    let mut chat = ChatState::default();
    chat.start(FIRST, Kind::Claude);
    assert!(chat.missed_rows(SECOND).is_none());
}

#[test]
fn the_chat_layout_draws_no_terminal_so_none_is_resized() {
    let mut app = app_with(&[(1, "cmd.exe /k claude")]);
    app.layout = Layout::Chat;
    assert!(app.visible().is_empty());
}

#[test]
fn keys_do_not_reach_a_terminal_while_the_chat_layout_is_shown() {
    let mut app = app_with(&[(1, "cmd.exe /k claude")]);
    app.layout = Layout::Chat;
    let key = iced::keyboard::Key::Character("x".into());
    let event = iced::keyboard::Event::KeyPressed {
        key: key.clone(),
        modified_key: key,
        physical_key: iced::keyboard::key::Physical::Unidentified(
            iced::keyboard::key::NativeCode::Unidentified,
        ),
        location: iced::keyboard::Location::Standard,
        modifiers: iced::keyboard::Modifiers::default(),
        text: Some("x".into()),
        repeat: false,
    };
    let _ = update(&mut app, Msg::Key(event));
    assert!(app.unsent.is_empty());
}

#[test]
fn chat_image_attachment_is_previewed_and_sent_as_a_quoted_path() {
    let mut app = app_with(&[(1, "cmd.exe /k claude")]);
    app.layout = Layout::Chat;
    app.chat.start(FIRST, Kind::Claude);
    let request = app.chat.attachment_request;
    let path = std::env::temp_dir()
        .join(format!(
            "dawsha-native-{}-screen capture.png",
            std::process::id()
        ))
        .to_string_lossy()
        .into_owned();
    let attachment = dawsha_desktop::chat::ChatAttachment {
        path: path.clone(),
        bytes: vec![137, 80, 78, 71, 13, 10, 26, 10],
    };
    let _ = update(
        &mut app,
        Msg::ChatImagePicked(FIRST, request, Ok(Some(attachment.clone()))),
    );
    assert_eq!(app.chat.attachments, vec![attachment]);

    app.chat.attachment_request = app.chat.attachment_request.saturating_add(1);
    let stale = dawsha_desktop::chat::ChatAttachment {
        path: std::env::temp_dir()
            .join(format!("dawsha-native-{}-old.png", std::process::id()))
            .to_string_lossy()
            .into_owned(),
        bytes: vec![137, 80, 78, 71, 13, 10, 26, 10],
    };
    let _ = update(
        &mut app,
        Msg::ChatImagePicked(FIRST, request, Ok(Some(stale))),
    );
    assert_eq!(
        app.chat.attachments.len(),
        1,
        "late picker result is ignored"
    );
    {
        let _view = dawsha_desktop::view::view(&app, iced::window::Id::unique());
    }

    let _ = update(&mut app, Msg::ChatDraft("Please inspect this image".into()));
    let _ = update(&mut app, Msg::ChatSend);
    assert!(matches!(
        app.unsent.as_slice(),
        [Message::Input { session: FIRST, bytes }]
            if String::from_utf8_lossy(bytes).starts_with(&format!("\"{path}\" Please inspect this image"))
    ));
    assert!(app.chat.attachments.is_empty());
}
