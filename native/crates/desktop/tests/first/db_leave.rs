//! Nothing unsaved in a grid is dropped without asking.
use crate::db_support;

use dawsha_desktop::app::{self, App, DbMsg, Msg};
use db_support::*;

fn quit(app: &mut App) {
    let task = app::update(app, Msg::Quit);
    drive(app, task);
}

#[test]
fn quitting_with_unsaved_rows_asks_and_cancel_keeps_them() {
    let _one = lock();
    let (mut app, _file) = ready("quit");
    send(&mut app, DbMsg::OpenTable("Customers".into(), false));
    paste(&mut app, 0, 1, "Changed");
    quit(&mut app);
    assert!(app.confirm_quit.is_some());
    let task = app::update(&mut app, Msg::CancelQuit);
    drive(&mut app, task);
    assert_eq!(app.db.pending_changes(), 1);
    assert!(app.confirm_quit.is_none());
}

#[test]
fn a_refused_value_still_counts_when_leaving() {
    let _one = lock();
    let (mut app, _file) = ready("refused-leave");
    send(&mut app, DbMsg::OpenTable("Customers".into(), false));
    paste(&mut app, 0, 3, "12,5k");
    quit(&mut app);
    assert!(app.confirm_quit.is_some());
    let task = app::update(&mut app, Msg::CancelQuit);
    drive(&mut app, task);
    let id = app.db.active.expect("open");
    send(&mut app, DbMsg::Close(id));
    assert!(app.db.confirm.is_some(), "the typed text is not lost");
    send(&mut app, DbMsg::Answer(false));
    assert!(app
        .db
        .active_doc()
        .is_some_and(|d| d.grid.editing.is_some()));
}

#[test]
fn removing_the_shown_connection_keeps_everything_when_cancelled() {
    let _one = lock();
    let (mut app, _file) = ready("remove-keep");
    send(&mut app, DbMsg::OpenTable("Customers".into(), false));
    paste(&mut app, 0, 1, "Changed");
    let selected = app.db.selected.clone();
    send(&mut app, DbMsg::AskRemove(selected));
    send(&mut app, DbMsg::Answer(false));
    assert_eq!(app.db.connections.len(), 1);
    assert_eq!(app.db.pending_changes(), 1);
}
