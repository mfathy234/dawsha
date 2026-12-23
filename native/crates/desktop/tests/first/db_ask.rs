//! "Ask agent" on a table, and a column's first width.
use crate::db_support;

use dawsha_desktop::app::{App, DbMsg};
use dawsha_desktop::pane::{Kind, Pane};
use db_support::*;

fn claude_pane() -> Pane {
    Pane::new(
        dawsha_core::snapshot::Snapshot {
            session: dawsha_core::ids::SessionId(9),
            generation: 1,
            seq: 0,
            cols: 10,
            rows: 1,
            lines: vec![String::new()],
            styles: vec![],
            cursor: dawsha_core::snapshot::Cursor { row: 0, col: 0 },
        },
        Kind::Claude,
    )
}

fn note(app: &App) -> String {
    let doc = app.db.active_doc().expect("document");
    doc.note.clone().unwrap_or_default()
}

#[test]
fn ask_agent_types_the_table_into_the_only_session_and_leaves_it_unsent() {
    let _one = lock();
    let (mut app, _file) = ready("ask-one");
    send(&mut app, DbMsg::OpenTable("Customers".into(), false));
    app.panes.push(claude_pane());
    send(&mut app, DbMsg::AskAgent);
    assert_eq!(app.db.menu, None);
    assert!(
        note(&app).ends_with("Press Enter there to send it."),
        "{}",
        note(&app)
    );
}
