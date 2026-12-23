//! The handover text an agent is given when the chat moves to it: the whole chat on a first join, the turns it missed on a
//! return, the budget, the divider line and the file it is written to when it is long.
use dawsha_core::ids::SessionId;
use dawsha_core::snapshot::{Cursor, Snapshot};
use dawsha_desktop::app::{update, App, Layout, Msg};
use dawsha_desktop::chat::ChatState;
use dawsha_desktop::chat::{Row, RowKind, RELAY_MARK};
use dawsha_desktop::chat_handover::{
    catch_up_handover, estimate_tokens, join_handover, write_handover, BUDGET_TOKENS,
};
use dawsha_desktop::chat_log::LogRead;
use dawsha_desktop::model_list::{as_set, Choice, Outgoing, Stage};
use dawsha_desktop::pane::{Kind, Pane};
use dawsha_desktop::settings::Settings;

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

const ENDING: &str = "The user's next message is below.";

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
    app.chat.next = Some(Outgoing {
        to: Choice {
            model: as_set(dawsha_models::Maker::Codex),
            effort: None,
        },
        once: false,
        text: "continue".into(),
        draft: "continue".into(),
        attachments: Vec::new(),
        resend: false,
        prepared: false,
        same: false,
        stage: Stage::Handing(SessionId(2)),
    });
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
