//! The popup that chooses a server and a database. Nothing here connects: answers are handed in.
use crate::db_support;

use dawsha_desktop::app::{pick_lines, PickLine};
use dawsha_desktop::app::{
    App, BesideMsg, DbConfirm, DbMsg, DbOp, DbPayload, DbResult, PickMsg, PickRow, Tag,
};
use db_support::*;
use serde_json::json;

fn pick(app: &mut App, message: PickMsg) {
    drop(start(app, DbMsg::Beside(BesideMsg::Pick(message))));
}

/// Hands in a server's answer to the newest request.
fn answer(app: &mut App, id: &str, outcome: Result<&[&str], &str>) {
    let result = DbResult {
        op: DbOp::Listing {
            connection: id.into(),
        },
        tag: Tag {
            request: app.db.request,
            connection: id.into(),
            doc: None,
        },
        outcome: outcome
            .map(|names| {
                DbPayload::Catalogs(
                    names.iter().map(|n| (*n).to_owned()).collect(),
                    String::new(),
                )
            })
            .map_err(str::to_owned),
        failed_change: None,
    };
    drop(start(app, DbMsg::Finished(Box::new(result))));
}

fn names(app: &App) -> Vec<String> {
    pick_lines(&app.db)
        .into_iter()
        .map(|line| match line {
            PickLine::Row { name, .. } => name,
            PickLine::Reading => "…".into(),
            PickLine::Failed { .. } => "!".into(),
            PickLine::Empty => "-".into(),
        })
        .collect()
}

/// The seeded SQLite file in use, with two servers saved beside it.
fn servers(label: &str) -> App {
    let (mut app, _file) = ready(label);
    for (id, name, engine) in [
        ("shop", "Shop server", "sqlserver"),
        ("bookings", "Bookings", "postgres"),
    ] {
        app.db
            .connections
            .push(json!({"id": id, "name": name, "engine": engine, "database": "main_db"}));
    }
    app
}

#[test]
fn looking_at_another_server_changes_nothing_until_a_database_is_chosen() {
    let _one = lock();
    let mut app = servers("pick-look");
    send(&mut app, DbMsg::OpenTable("Customers".into(), false));
    let (selected, tables) = (app.db.selected.clone(), app.db.tables.len());
    pick(&mut app, PickMsg::Toggle);
    assert_eq!(names(&app), ["Sales", "Shop server", "Bookings"]);

    pick(&mut app, PickMsg::Press(PickRow::Server("shop".into())));
    assert_eq!(names(&app), ["Sales", "Shop server", "…", "Bookings"]);
    answer(&mut app, "shop", Ok(&["shop_live", "shop_reports"]));
    pick(&mut app, PickMsg::Press(PickRow::Server("bookings".into())));
    answer(&mut app, "bookings", Err("nothing answers"));
    assert_eq!(
        names(&app),
        [
            "Sales",
            "Shop server",
            "shop_live",
            "shop_reports",
            "Bookings",
            "!"
        ]
    );
    assert_eq!(
        (app.db.selected.clone(), app.db.tables.len()),
        (selected, tables)
    );
    assert!(app.db.active_doc().is_some() && app.db.explorer_error.is_none());

    // Typing finds a database that is already listed, and Enter opens it.
    pick(&mut app, PickMsg::Query("REP".into()));
    assert_eq!(names(&app), ["Shop server", "shop_reports"]);
    pick(&mut app, PickMsg::Enter);
    assert_eq!(app.db.selected, "shop");
    assert_eq!(app.db.selected_database, "shop_reports");
    assert!(app.db.menu.is_none() && app.db.docs.is_empty());
}

#[test]
fn unsaved_rows_are_asked_about_before_another_database_opens() {
    let _one = lock();
    let mut app = servers("pick-unsaved");
    send(&mut app, DbMsg::OpenTable("Customers".into(), false));
    paste(&mut app, 0, 1, "Changed");
    let selected = app.db.selected.clone();
    pick(&mut app, PickMsg::Toggle);
    let live = PickRow::Database("bookings".into(), "live".into());
    pick(&mut app, PickMsg::Press(live));
    assert_eq!(
        app.db.confirm,
        Some(DbConfirm::Switch {
            id: "bookings".into(),
            database: "live".into()
        })
    );
    send(&mut app, DbMsg::Answer(false));
    assert_eq!((app.db.pending_changes(), &app.db.selected), (1, &selected));
}
