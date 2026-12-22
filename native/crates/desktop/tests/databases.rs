//! Behaviour of the Databases screen: files, navigation, documents and editing.

mod db_support;

use dawsha_desktop::app::{self, DbConfirm, DbMsg, DocKind, GridMsg, Layout, Msg};
use dawsha_desktop::services_ui::Page;
use db_support::*;
use serde_json::{json, Value};

#[test]
fn a_damaged_connections_file_is_reported_and_left_alone() {
    let _one = lock();
    let file = sqlite("damaged", SEED);
    let mut app = new_app();
    send(&mut app, DbMsg::Load);
    add_connection(&mut app, "Sales", &file, false);
    let store = std::fs::read_dir(data_dir())
        .expect("data folder")
        .flatten()
        .map(|entry| entry.path())
        .find(|path| std::fs::read_to_string(path).is_ok_and(|text| text.contains("Sales")))
        .expect("the connections file");
    std::fs::write(&store, "{ not json").expect("damage");

    let mut again = new_app();
    send(&mut again, DbMsg::Load);
    let error = again
        .db
        .load_error
        .clone()
        .expect("an error, not an empty list");
    let name = store.file_name().and_then(|n| n.to_str()).expect("name");
    assert!(error.contains(name), "{error}");

    send(&mut again, DbMsg::OpenForm);
    send(&mut again, DbMsg::Field("engine", "sqlite".into()));
    send(&mut again, DbMsg::Field("name", "Other".into()));
    send(&mut again, DbMsg::Field("file", file.display().to_string()));
    send(&mut again, DbMsg::Save);
    assert_eq!(
        std::fs::read_to_string(&store).expect("still there"),
        "{ not json"
    );
    std::fs::remove_file(store).expect("cleanup");
}

#[test]
fn the_databases_page_stays_through_start_and_a_project_change() {
    let mut app = new_app();
    let _ = app::update(&mut app, Msg::SetLayout(Layout::Databases));
    assert_eq!(app.services.page, Page::Databases);
    let folder = home().display().to_string();
    let _ = app::update(&mut app, Msg::UseFolder(folder));
    assert_eq!(app.services.page, Page::Databases);
}

#[test]
fn saving_a_name_with_spaces_selects_it_and_switching_never_opens_the_dialog() {
    let _one = lock();
    let (mut app, file) = ready("names");
    let first = app.db.selected.clone();
    add_connection(&mut app, "Stock ", &file, false);
    assert_ne!(app.db.selected, first);
    assert_eq!(app.db.connection_text("name"), "Stock");
    assert_eq!(app.db.tables.len(), 2);
    send(&mut app, DbMsg::SwitchConnection(first.clone()));
    assert_eq!(app.db.selected, first);
    assert!(!app.db.connection_dialog_open);
    assert_eq!(app.db.tables.len(), 2);
}

#[test]
fn the_start_variable_opens_the_connection_and_the_table() {
    let _one = lock();
    let (_, _file) = ready("demo");
    let mut app = new_app();
    let _ = app::update(&mut app, Msg::SetLayout(Layout::Databases));
    send(&mut app, DbMsg::Demo("Sales/Customers".into()));
    send(&mut app, DbMsg::Load);
    let doc = app.db.active_doc().expect("the table is open");
    assert_eq!(doc.title(app.db.engine()), "Customers");
    assert_eq!(doc.rows().len(), 3);
    assert_eq!(doc.rows()[2][1], json!("ليلى الحداد"));
    assert!(doc.edits.is_some());
    assert!(
        doc.summary.starts_with("3 rows · ")
            && doc
                .summary
                .ends_with("Editing on, CustomerId identifies each row"),
        "{}",
        doc.summary
    );
}

#[test]
fn a_table_click_previews_and_sorting_or_double_click_keeps_the_tab() {
    let _one = lock();
    let (mut app, _file) = ready("preview");
    send(&mut app, DbMsg::OpenTable("Customers".into(), false));
    send(&mut app, DbMsg::OpenTable("Orders".into(), false));
    assert_eq!(app.db.docs.len(), 1);
    send(&mut app, DbMsg::OpenTable("Orders".into(), true));
    send(&mut app, DbMsg::OpenTable("Customers".into(), false));
    assert_eq!(app.db.docs.len(), 2);
    grid(&mut app, GridMsg::Sort(1));
    let doc = app.db.active_doc().expect("open");
    assert!(doc.keep);
    assert_eq!(doc.grid.order, vec![1, 0, 2]);
    grid(&mut app, GridMsg::Filter("ahmed".into()));
    assert_eq!(app.db.active_doc().expect("open").grid.order, vec![1]);
    let ids: Vec<u64> = app.db.docs.iter().map(|d| d.id).collect();
    for id in ids {
        send(&mut app, DbMsg::Close(id));
    }
    assert!(app.db.docs.is_empty() && app.db.active.is_none());
}

fn type_sql(app: &mut dawsha_desktop::app::App, sql: &str) {
    use iced::widget::text_editor::{Action, Edit};
    send(app, DbMsg::Edit(Action::SelectAll));
    send(
        app,
        DbMsg::Edit(Action::Edit(Edit::Paste(std::sync::Arc::new(
            sql.to_owned(),
        )))),
    );
}

#[test]
fn each_tab_keeps_its_own_run_and_a_late_answer_stays_with_it() {
    let _one = lock();
    let (mut app, _file) = ready("late");
    send(&mut app, DbMsg::NewQuery);
    let first = app.db.active.expect("first");
    type_sql(&mut app, "SELECT FullName FROM Customers;\nSELECT 2;");
    use iced::widget::text_editor::{Action, Motion};
    send(&mut app, DbMsg::Edit(Action::Move(Motion::DocumentStart)));
    let slow = start(&mut app, DbMsg::Run);
    assert!(app.db.active_doc().expect("first").running.is_some());

    send(&mut app, DbMsg::NewQuery);
    type_sql(&mut app, "SELECT OrderId FROM Orders");
    send(&mut app, DbMsg::Run);
    let second = app.db.active_doc().expect("second");
    assert!(second.running.is_none() && second.result.is_some());

    drive(&mut app, slow);
    assert_ne!(app.db.active, Some(first));
    let done = app.db.doc_mut(first).expect("first");
    assert_eq!(
        done.result.as_ref().expect("its rows").columns,
        ["FullName"]
    );
    assert!(done.running.is_none());

    send(&mut app, DbMsg::Activate(first));
    let again = start(&mut app, DbMsg::Run);
    send(&mut app, DbMsg::Close(first));
    drive(&mut app, again);
    assert_eq!(app.db.docs.len(), 1);
    assert_eq!(
        app.db
            .active_doc()
            .expect("other")
            .result
            .as_ref()
            .expect("kept")
            .columns,
        ["OrderId"]
    );
}

#[test]
fn writes_ask_first_and_a_read_only_connection_refuses_them() {
    let _one = lock();
    let (mut app, file) = ready("writes");
    send(&mut app, DbMsg::NewQuery);
    type_sql(&mut app, "DELETE FROM Customers");
    send(&mut app, DbMsg::Run);
    assert!(matches!(app.db.confirm, Some(DbConfirm::Write { .. })));
    send(&mut app, DbMsg::Answer(false));
    assert_eq!(
        read(&file, "SELECT COUNT(*) FROM Customers")[0][0],
        json!(3)
    );
    send(&mut app, DbMsg::Run);
    send(&mut app, DbMsg::Answer(true));
    assert_eq!(
        read(&file, "SELECT COUNT(*) FROM Customers")[0][0],
        json!(0)
    );

    add_connection(&mut app, "Frozen", &file, true);
    send(&mut app, DbMsg::NewQuery);
    type_sql(&mut app, "DELETE FROM Orders");
    send(&mut app, DbMsg::Run);
    let error = app
        .db
        .active_doc()
        .and_then(|d| d.error.clone())
        .expect("refused");
    assert_eq!(
        error.message,
        "Frozen is read only, so this statement was not run. Turn off read only on the connection to change data."
    );
}

#[test]
fn edits_are_held_until_save_and_written_together() {
    let _one = lock();
    let (mut app, file) = ready("edits");
    send(&mut app, DbMsg::OpenTable("Customers".into(), false));
    paste(&mut app, 0, 2, "new@x.example");
    grid(&mut app, GridMsg::Pick(1, 3));
    grid(&mut app, GridMsg::Edit(0, 3));
    grid(&mut app, GridMsg::SetNull);
    grid(&mut app, GridMsg::AddRow);
    paste(&mut app, 3, 1, "Mariam Saleh");
    grid(&mut app, GridMsg::AskDelete(1));
    send(&mut app, DbMsg::Answer(true));
    let doc = app.db.active_doc().expect("open");
    assert_eq!(doc.pending(), 3);
    assert_eq!(
        doc.edits.as_ref().expect("editable").summary(),
        "2 edits, 1 new row, 1 delete"
    );
    assert_eq!(doc.previews.len(), 3);
    assert_eq!(
        read(&file, "SELECT COUNT(*) FROM Customers")[0][0],
        json!(3)
    );

    grid(&mut app, GridMsg::Save);
    let doc = app.db.active_doc().expect("open");
    assert_eq!(doc.save_error, None);
    assert_eq!(doc.pending(), 0);
    assert_eq!(doc.note.as_deref(), Some("Saved 3 changes to Customers"));
    assert_eq!(
        read(
            &file,
            "SELECT FullName, Email, CreditLimit FROM Customers ORDER BY CustomerId"
        ),
        vec![
            vec![json!("Hannah Becker"), json!("new@x.example"), Value::Null],
            vec![json!("ليلى الحداد"), json!("l@x.example"), json!(5)],
            vec![json!("Mariam Saleh"), Value::Null, Value::Null],
        ]
    );
}

#[test]
fn a_refused_value_or_save_keeps_the_typing_and_nothing_is_lost_without_asking() {
    let _one = lock();
    let (mut app, file) = ready("refused");
    send(&mut app, DbMsg::OpenTable("Customers".into(), false));
    paste(&mut app, 0, 3, "12,5k");
    let cell = app.db.active_doc().and_then(|d| d.grid.editing.as_ref());
    assert_eq!(
        cell.and_then(|c| c.error.as_deref()),
        Some("CreditLimit takes a number like 12500.50. You typed \"12,5k\".")
    );
    grid(&mut app, GridMsg::Cancel);

    paste(&mut app, 0, 2, "a@x.example");
    grid(&mut app, GridMsg::Save);
    let doc = app.db.active_doc().expect("open");
    assert!(doc
        .save_error
        .as_deref()
        .is_some_and(|e| e.contains("UNIQUE")));
    assert!(doc.edits.as_ref().expect("editable").is_failed(0));
    assert_eq!(doc.pending(), 1);
    assert_eq!(
        read(&file, "SELECT Email FROM Customers WHERE CustomerId=1")[0][0],
        json!("h@x.example")
    );

    let id = app.db.active.expect("open");
    send(&mut app, DbMsg::Close(id));
    assert_eq!(app.db.confirm, Some(DbConfirm::CloseDoc { doc: id }));
    send(&mut app, DbMsg::Answer(false));
    grid(&mut app, GridMsg::Reload);
    assert_eq!(app.db.confirm, Some(DbConfirm::Reload { doc: id }));
    send(&mut app, DbMsg::Answer(false));
    add_connection(&mut app, "Second", &file, false);
    assert_eq!(
        app.db.docs.len(),
        1,
        "saving a connection keeps unsaved edits"
    );
    let second = app.db.connections.last().and_then(|c| c["id"].as_str());
    let second = second.expect("second").to_owned();
    send(&mut app, DbMsg::SwitchConnection(second.clone()));
    assert_eq!(app.db.confirm, Some(DbConfirm::Switch { id: second }));
    send(&mut app, DbMsg::Answer(false));
    assert_eq!(app.db.pending_changes(), 1);
}

#[test]
fn saved_queries_history_and_columns_belong_to_the_connection() {
    let _one = lock();
    let (mut app, _file) = ready("saved");
    send(&mut app, DbMsg::ToggleTable("Customers".into()));
    let columns = app.db.table_columns.get("Customers").expect("read");
    assert_eq!(columns.as_ref().expect("columns").columns.len(), 4);
    send(&mut app, DbMsg::OpenTable("Customers".into(), false));
    send(&mut app, DbMsg::QueryTable);
    let doc = app.db.active_doc().expect("query");
    assert!(matches!(doc.kind, DocKind::Query { number: 1 }));
    assert_eq!(
        doc.editor.text().trim(),
        "SELECT *\nFROM \"Customers\"\nLIMIT 100;"
    );
    send(&mut app, DbMsg::Run);
    send(&mut app, DbMsg::AskSave);
    send(&mut app, DbMsg::SaveName("All customers".into()));
    send(&mut app, DbMsg::ConfirmSave);
    assert_eq!(app.db.saved.len(), 1);
    send(&mut app, DbMsg::AskSave);
    send(&mut app, DbMsg::SaveName("all customers".into()));
    send(&mut app, DbMsg::ConfirmSave);
    assert!(matches!(
        app.db.confirm,
        Some(DbConfirm::ReplaceSaved { .. })
    ));
    send(&mut app, DbMsg::Answer(true));
    assert_eq!(app.db.saved.len(), 1);
    send(
        &mut app,
        DbMsg::Menu(Some(dawsha_desktop::app::DbMenu::History)),
    );
    assert_eq!(app.db.history.len(), 1);
    let id = app.db.saved[0].id.clone();
    send(&mut app, DbMsg::AskDeleteSaved(id));
    send(&mut app, DbMsg::Answer(true));
    assert!(app.db.saved.is_empty());
    let selected = app.db.selected.clone();
    send(&mut app, DbMsg::AskRemove(selected));
    send(&mut app, DbMsg::Answer(true));
    assert!(app.db.connections.is_empty() && app.db.docs.is_empty());
}
