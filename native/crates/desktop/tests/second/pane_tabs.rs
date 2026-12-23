//! Pane tabs end only what is closed, ask before ending several, and never resume a conversation
//! beside itself.

use dawsha_core::ids::SessionId;
use dawsha_core::message::Message;
use dawsha_core::snapshot::{Cursor, Snapshot};
use dawsha_desktop::app::tabs::TabsMsg;
use dawsha_desktop::app::{apply, update, App, Msg};
use dawsha_desktop::settings::Settings;

fn app() -> App {
    let mut app = App::new(None, String::new(), Settings::default());
    for id in 1..=3 {
        let session = SessionId(id);
        apply(
            &mut app,
            Message::Info {
                session,
                command: "claude.exe".into(),
            },
        );
        apply(
            &mut app,
            Message::Snapshot(Snapshot {
                session,
                generation: 1,
                seq: 0,
                cols: 60,
                rows: 1,
                lines: vec![String::new()],
                styles: Vec::new(),
                cursor: Cursor { row: 0, col: 0 },
            }),
        );
    }
    app.panes[1].group = Some(SessionId(1));
    app.panes[1].behind = true;
    app
}

fn killed(app: &App) -> Vec<u64> {
    app.unsent
        .iter()
        .filter_map(|m| match m {
            Message::Kill { session } => Some(session.0),
            _ => None,
        })
        .collect()
}

#[test]
fn closing_a_tab_ends_only_that_tab() {
    let mut app = app();
    let _ = update(&mut app, Msg::AskClose(0));
    assert!(killed(&app).is_empty());
    let _ = update(&mut app, Msg::ConfirmClose);
    assert_eq!(killed(&app), [1]);
    assert_eq!(app.panes.len(), 2);
    assert!(app.panes.iter().all(|p| !p.behind));
}

#[test]
fn closing_a_pane_with_tabs_asks_first() {
    let mut app = app();
    let _ = update(&mut app, Msg::Tabs(TabsMsg::AskClosePane(1)));
    assert!(killed(&app).is_empty());
    let _ = update(&mut app, Msg::Tabs(TabsMsg::KeepPane));
    let _ = update(&mut app, Msg::Tabs(TabsMsg::ClosePane));
    assert!(killed(&app).is_empty());
    let _ = update(&mut app, Msg::Tabs(TabsMsg::AskClosePane(1)));
    let _ = update(&mut app, Msg::Tabs(TabsMsg::ClosePane));
    assert_eq!(killed(&app), [1, 2]);
    assert_eq!(app.panes.len(), 1);
}

#[test]
fn reopening_an_open_conversation_starts_nothing() {
    let mut app = app();
    app.panes[0].agent_session = Some("one".into());
    app.panes[2].agent_session = Some("one".into());
    let _ = update(&mut app, Msg::AskClose(0));
    let _ = update(&mut app, Msg::ConfirmClose);
    let _ = update(&mut app, Msg::Tabs(TabsMsg::Reopen));
    assert!(!app
        .unsent
        .iter()
        .any(|m| matches!(m, Message::Spawn { .. } | Message::SpawnAsk { .. })));
}
