//! The handover text an agent is given when the chat moves to it: the whole chat on a first join, the turns it missed on a
//! return, the budget, the divider line and the file it is written to when it is long.
use dawsha_core::ids::SessionId;
use dawsha_core::snapshot::{Cursor, Snapshot};
use dawsha_desktop::app::{update, App, Layout, Msg};
use dawsha_desktop::chat::ChatState;
use dawsha_desktop::chat::{Row, RowKind, RELAY_MARK};
use dawsha_desktop::chat_handover::{
    catch_up_handover, delivery, divider_text, estimate_tokens, format_tokens, join_handover,
    pointer_prompt, write_handover, Delivery, BUDGET_TOKENS, INLINE_MAX,
};
use dawsha_desktop::chat_log::LogRead;
use dawsha_desktop::pane::{Kind, Pane};
use dawsha_desktop::settings::Settings;
use std::path::Path;

fn row(kind: RowKind, who: &str, text: &str) -> Row {
    Row {
        tool: None,
        kind,
        who: who.into(),
        text: text.into(),
        session: None,
        turn_index: None,
        images: Vec::new(),
        image_indices: Vec::new(),
        image_errors: Vec::new(),
    }
}

fn user(text: &str) -> Row {
    row(RowKind::User, "You", text)
}

fn reply(who: &str, text: &str) -> Row {
    row(RowKind::Reply, who, text)
}

const ENDING: &str = "Reply with one short line saying you are caught up, then wait for the user.";

#[test]
fn a_first_join_gets_the_whole_chat_and_names_who_answered() {
    let rows = [user("hi"), reply("Claude Code", "hello"), user("عربي")];
    let handover = join_handover("demo", &rows);
    assert!(handover.text.starts_with(&format!(
        "{RELAY_MARK} You are joining a chat that is already under way in demo."
    )));
    assert!(handover
        .text
        .contains("It has 2 turns, answered by Claude Code."));
    assert!(handover
        .text
        .contains("User: hi\nClaude Code: hello\nUser: عربي"));
    assert!(handover.text.ends_with(ENDING));
    assert_eq!(
        (handover.turns, handover.joined, handover.trimmed),
        (2, true, false)
    );
    assert_eq!(handover.tokens, estimate_tokens(&handover.text));
}

#[test]
fn a_return_gets_only_what_it_missed_and_who_handled_it() {
    let missed = [user("two"), reply("Codex", "b")];
    let handover = catch_up_handover(&missed, &["Codex".to_string()]);
    assert!(handover.text.starts_with(&format!(
        "{RELAY_MARK} You are the active agent again. While you were away Codex handled 1 turn"
    )));
    assert!(handover
        .text
        .contains("--- what you missed ---\nUser: two\nCodex: b\n--- end ---"));
    assert!(handover.text.ends_with(ENDING));
    assert!(!handover.joined);
}

#[test]
fn a_return_with_nothing_missed_says_so() {
    let handover = catch_up_handover(&[], &[]);
    assert!(handover
        .text
        .contains("Nothing was said while you were away."));
    assert!(!handover.text.contains("--- what you missed ---"));
    assert_eq!(
        divider_text("Claude Code", &handover),
        "Switched back to Claude Code · nothing missed"
    );
}

#[test]
fn the_divider_names_the_agent_and_what_it_was_given() {
    let join = join_handover("demo", &[user("hi")]);
    let line = divider_text("Codex", &join);
    assert!(line.starts_with("Switched to Codex · got the whole chat: 1 turn, "));
    assert!(line.ends_with("tokens, nothing trimmed"));
    let back = catch_up_handover(&[user("two")], &["Codex".to_string()]);
    assert!(divider_text("Claude Code", &back)
        .starts_with("Switched back to Claude Code · caught up on 1 turn, "));
}

#[test]
fn a_short_first_join_is_typed_in_and_everything_else_is_a_file() {
    let short = join_handover("demo", &[user("hi")]);
    assert_eq!(delivery(&short), Delivery::Inline);
    let long = join_handover("demo", &[user(&"x".repeat(INLINE_MAX + 100))]);
    assert!(long.text.chars().count() > INLINE_MAX);
    assert_eq!(delivery(&long), Delivery::File);
    assert_eq!(
        delivery(&catch_up_handover(&[user("two")], &[])),
        Delivery::File
    );
}

#[test]
fn over_the_budget_the_oldest_tool_rows_go_and_the_user_is_never_cut() {
    let mut rows = vec![user("keep me")];
    rows.extend((0..1000).map(|n| {
        row(
            RowKind::Tool,
            "Tool",
            &format!("cargo test {n} {}", "y".repeat(280)),
        )
    }));
    rows.push(user("and me"));
    let handover = join_handover("demo", &rows);
    assert!(handover.trimmed);
    assert!(handover.text.contains("User: keep me"));
    assert!(handover.text.contains("User: and me"));
    assert!(handover.text.chars().count() < BUDGET_TOKENS * 4 + 2_000);
}

#[test]
fn over_the_budget_long_replies_are_shortened_when_the_tools_are_not_enough() {
    let rows = [user("keep me"), reply("Codex", &"z".repeat(200_000))];
    let handover = join_handover("demo", &rows);
    assert!(handover.trimmed);
    assert!(handover.text.contains("Codex: "));
    assert!(handover.text.contains(" [shortened]"));
    assert!(handover.text.contains("User: keep me"));
    assert!(handover.text.chars().count() < BUDGET_TOKENS * 4);
}

#[test]
fn the_pointer_message_names_the_file_and_the_marker() {
    let handover = join_handover("demo", &[user("hi")]);
    let prompt = pointer_prompt(&handover, Path::new("C:/temp/dawsha-relay/handover-1.md"));
    assert!(prompt.starts_with(RELAY_MARK));
    assert!(prompt.contains("Read the file \"C:/temp/dawsha-relay/handover-1.md\" first"));
    assert!(prompt.contains("1 turn of the chat"));
}

#[test]
fn token_counts_read_like_the_chat_shows_them() {
    assert_eq!(estimate_tokens("abcd"), 1);
    assert_eq!(estimate_tokens("abcde"), 2);
    assert_eq!(format_tokens(340), "~340");
    assert_eq!(format_tokens(1200), "~1.2k");
    assert_eq!(format_tokens(18000), "~18k");
}

#[test]
fn a_handover_file_is_written_into_its_folder_and_read_back() {
    let dir = std::env::temp_dir().join(format!("dawsha-chat-handover-{}", std::process::id()));
    let text = "Привет · مرحبا";
    let path = write_handover(&dir, "relay-1", "handover-test.md", text).unwrap_or_default();
    assert!(path.starts_with(dir.join("relay-1")));
    assert_eq!(std::fs::read_to_string(&path).unwrap_or_default(), text);
    let _ = std::fs::remove_dir_all(&dir);
}

#[test]
fn relay_handover_files_keep_only_the_newest_thirty_per_relay() {
    let dir = std::env::temp_dir().join(format!("dawsha-relay-prune-{}", std::process::id()));
    for index in 0..31 {
        let name = format!("handover-{index:02}.md");
        let _ = write_handover(&dir, "relay-a", &name, &name);
    }
    let entries = std::fs::read_dir(dir.join("relay-a")).expect("relay folder should exist");
    assert_eq!(entries.count(), 30);
}

#[test]
fn an_oversized_relay_handover_is_rejected_before_writing() {
    let dir = std::env::temp_dir().join(format!("dawsha-relay-oversize-{}", std::process::id()));
    let text = "x".repeat(2_000_001);
    assert!(write_handover(&dir, "relay-a", "handover-too-large.md", &text).is_err());
    assert!(!dir.exists());
}

#[test]
fn a_written_handover_is_reachable_from_the_chat_view_and_can_be_revealed() {
    let root = std::env::temp_dir().join(format!(
        "dawsha-native-{}-handover-view",
        std::process::id()
    ));
    std::fs::create_dir_all(&root).expect("temporary handover folder is created");
    let path = root.join("handover-test.md");
    std::fs::write(&path, "transcript").expect("temporary transcript is written");
    let mut app = App::new(None, String::new(), Settings::default());
    app.layout = Layout::Chat;
    *app.chat = ChatState::default();
    app.chat.start(SessionId(1), Kind::Claude);
    app.chat.switching = true;
    let request = app.chat.switch_request;
    app.panes.push(Pane::new(
        Snapshot {
            session: SessionId(2),
            generation: 1,
            seq: 0,
            cols: 20,
            rows: 4,
            lines: vec![String::new(); 4],
            styles: Vec::new(),
            cursor: Cursor { row: 0, col: 0 },
        },
        Kind::Codex,
    ));
    let handover = catch_up_handover(&[user("continue")], &["Claude Code".into()]);
    let _ = update(
        &mut app,
        Msg::HandoverWritten(
            SessionId(2),
            request,
            LogRead {
                plan: Default::default(),
                turns: Vec::new(),
                handovers: 0,
                todo: None,
                ask: None,
                background: Vec::new(),
                images: Vec::new(),
                image_start: 0,
            },
            handover,
            Ok(path.clone()),
        ),
    );

    assert_eq!(app.chat.handover_file.as_deref(), Some(path.as_path()));
    assert!(!app.chat.switching);
    {
        let _view = dawsha_desktop::view::view(&app, iced::window::Id::unique());
    }
    let _ = update(&mut app, Msg::RevealHandover);
    assert!(app.chat.handover_file.is_some());
}
