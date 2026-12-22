//! "Ask agent" on a table, and a column's first width.
mod db_support;

use dawsha_desktop::app::{App, DbMenu, DbMsg};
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
fn ask_agent_offers_new_sessions_when_none_is_open() {
    let _one = lock();
    let (mut app, _file) = ready("ask-none");
    send(&mut app, DbMsg::AskAgent);
    assert_eq!(app.db.menu, None, "nothing to ask about without a table");
    send(&mut app, DbMsg::OpenTable("Customers".into(), false));
    send(&mut app, DbMsg::AskAgent);
    assert_eq!(app.db.menu, Some(DbMenu::Agent));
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

#[test]
fn a_columns_first_width_fits_its_name_and_type() {
    let _one = lock();
    let file = sqlite(
        "ask-width",
        "CREATE TABLE Limits(Id INTEGER PRIMARY KEY, CreditLimit DECIMAL(10,2));
         INSERT INTO Limits VALUES(1,2);",
    );
    let mut app = new_app();
    send(&mut app, DbMsg::Load);
    add_connection(&mut app, "Sales", &file, false);
    send(&mut app, DbMsg::OpenTable("Limits".into(), true));
    let widths = &app.db.active_doc().expect("document").grid.widths;
    let header = "CreditLimit".len() as f32 * 8.0 + "decimal(10,2)".len() as f32 * 7.0 + 44.0;
    assert!(widths[1] >= header, "{widths:?}");
}
