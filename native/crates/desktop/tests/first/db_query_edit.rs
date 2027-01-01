//! Rows of a query are edited only when they are one table's rows.
use crate::db_support;

use dawsha_desktop::app::{App, DbMsg, GridMsg};
use db_support::*;
use iced::widget::text_editor::{Action, Edit};
use serde_json::json;

fn run(app: &mut App, sql: &str) {
    send(app, DbMsg::Edit(Action::SelectAll));
    let paste = Edit::Paste(std::sync::Arc::new(sql.to_owned()));
    send(app, DbMsg::Edit(Action::Edit(paste)));
    send(app, DbMsg::Run);
}

fn editable(app: &App) -> bool {
    app.db.active_doc().is_some_and(|d| d.edits.is_some())
}

fn notice(app: &App) -> String {
    app.db
        .active_doc()
        .and_then(|d| d.notice.clone())
        .unwrap_or_default()
}

#[test]
fn a_plain_query_on_one_table_is_edited_and_saved() {
    let _one = lock();
    let (mut app, file) = ready("query-edit");
    send(&mut app, DbMsg::NewQuery);
    run(
        &mut app,
        "SELECT CustomerId, FullName FROM Customers ORDER BY CustomerId",
    );
    assert!(editable(&app), "{}", notice(&app));
    let doc = app.db.active_doc().expect("open");
    assert!(doc
        .summary
        .ends_with("Editing on, CustomerId identifies each row"));
    paste(&mut app, 0, 1, "Hannah B.");
    grid(&mut app, GridMsg::Save);
    send(&mut app, DbMsg::Answer(true));
    assert_eq!(
        read(&file, "SELECT FullName FROM Customers WHERE CustomerId=1")[0][0],
        json!("Hannah B.")
    );
    let doc = app.db.active_doc().expect("open");
    assert_eq!(doc.note.as_deref(), Some("Saved 1 change to Customers"));
    assert_eq!(doc.pending(), 0);
    assert_eq!(doc.value(0, 1), json!("Hannah B."), "the query ran again");
    assert!(editable(&app));
}

#[test]
fn a_join_group_computed_renamed_or_keyless_result_is_never_editable() {
    let _one = lock();
    let (mut app, _file) = ready("query-off");
    send(&mut app, DbMsg::NewQuery);
    for sql in [
        "SELECT c.* FROM Customers c JOIN Orders o ON 1",
        "SELECT CustomerId FROM Customers GROUP BY CustomerId",
        "SELECT CustomerId, upper(FullName) FROM Customers",
        "SELECT CustomerId, Email AS FullName FROM Customers",
        "SELECT FullName FROM Customers",
        "SELECT CustomerId, * FROM Customers",
    ] {
        run(&mut app, sql);
        assert!(!editable(&app), "{sql}");
        assert!(!notice(&app).is_empty(), "{sql}");
    }
    run(&mut app, "SELECT FullName FROM Customers");
    assert_eq!(
        notice(&app),
        "The result leaves out CustomerId, the key that tells rows apart. Add it to the SELECT, or open the table itself."
    );
}

#[test]
fn running_again_over_unsaved_edits_asks_first() {
    let _one = lock();
    let (mut app, _file) = ready("query-rerun");
    send(&mut app, DbMsg::NewQuery);
    run(&mut app, "SELECT * FROM Customers");
    paste(&mut app, 0, 1, "Changed");
    send(&mut app, DbMsg::Explain);
    let plan = app.db.active_doc().and_then(|d| d.plan.clone());
    assert!(plan.is_some(), "Explain shows a plan");
    assert_eq!(app.db.pending_changes(), 1, "a plan keeps the edits");
    send(&mut app, DbMsg::Run);
    assert!(app.db.confirm.is_some());
    send(&mut app, DbMsg::Answer(false));
    assert_eq!(app.db.pending_changes(), 1);
    send(&mut app, DbMsg::Run);
    send(&mut app, DbMsg::Answer(true));
    assert_eq!(app.db.pending_changes(), 0);
    assert!(editable(&app));
}

#[test]
fn a_statement_that_ran_says_so_when_the_history_cannot_be_saved() {
    let _one = lock();
    let (mut app, file) = ready("query-history");
    // A folder in the history file's place, so it can be neither read nor written.
    let blocked = data_dir().join("db-query-history.json");
    std::fs::create_dir_all(&blocked).expect("blocks the history");
    send(&mut app, DbMsg::NewQuery);
    run(&mut app, "INSERT INTO Orders(CustomerId) VALUES(7)");
    send(&mut app, DbMsg::Answer(true));
    let doc = app.db.active_doc().expect("open");
    let (summary, error) = (doc.summary.clone(), doc.error.clone());
    run(&mut app, "SELECT * FROM Nowhere");
    let refused = app.db.active_doc().expect("open").error.clone();
    std::fs::remove_dir(&blocked).expect("the history is free again");
    assert!(error.is_none(), "{error:?}");
    assert!(
        summary.starts_with("Statement ran · 1 row affected")
            && summary.ends_with("The query history could not be saved"),
        "{summary}"
    );
    let orders = read(&file, "SELECT count(*) FROM Orders WHERE CustomerId=7");
    assert_eq!(orders[0][0], json!(1), "written once");
    let refused = format!("{refused:?}");
    assert!(
        refused.contains("Nowhere") && refused.contains("history could not be saved"),
        "{refused}"
    );
}
