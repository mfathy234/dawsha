//! The database pane beside the terminals: opening and closing, what is asked first, the rows handed to a session
//! and who gets the keyboard.
use crate::db_support;

use dawsha_core::message::Message;
use dawsha_desktop::app::rows_text::{clean, text, Rows, CELL_CHARS};
use dawsha_desktop::app::{
    db_watch_judge, update, App, BesideMsg, DbConfirm, DbMsg, DbWatch, GridMsg, Layout, Msg,
};
use dawsha_desktop::pane::{Kind, Pane};
use dawsha_desktop::settings::Settings;
use db_support::*;
use serde_json::{json, Map, Value};
use std::time::Instant;

fn agent(session: u64) -> Pane {
    Pane::new(
        dawsha_core::snapshot::Snapshot {
            session: dawsha_core::ids::SessionId(session),
            generation: 1,
            seq: 0,
            cols: 40,
            rows: 4,
            lines: vec![String::new(); 4],
            styles: vec![],
            cursor: dawsha_core::snapshot::Cursor { row: 0, col: 0 },
        },
        Kind::Claude,
    )
}

fn beside(app: &mut App, message: BesideMsg) {
    send(app, DbMsg::Beside(message));
}

fn pasted(app: &App) -> Vec<String> {
    app.unsent
        .iter()
        .filter_map(|message| match message {
            Message::PasteText { text, .. } => Some(text.clone()),
            _ => None,
        })
        .collect()
}

#[test]
fn rows_become_a_table_no_cell_can_break_out_of() {
    let columns = vec!["id".to_owned(), "na|me".to_owned(), "note".to_owned()];
    let rows = vec![
        vec![json!(1), json!("ليلى الحداد"), Value::Null],
        vec![
            json!(2),
            json!("a|b\\c"),
            json!("line one\r\nrm -rf /\u{1b}[2J\u{7}\u{9b}31m\u{202e}end"),
        ],
        vec![json!(3), json!("x".repeat(500)), json!("")],
    ];
    let table = text(&Rows {
        database: "Sales\nDROP",
        table: Some("Customers"),
        columns: &columns,
        rows: &rows,
        total: 3,
    });
    let lines: Vec<&str> = table.split('\n').collect();
    assert_eq!(
        lines.len(),
        6,
        "one line of words, a head, a rule, three rows"
    );
    assert_eq!(
        lines[0],
        "From the Sales DROP database, table Customers (3 rows):"
    );
    assert_eq!(lines[1], "| id | na\\|me | note |");
    assert_eq!(lines[2], "| --- | --- | --- |");
    assert_eq!(lines[3], "| 1 | ليلى الحداد | NULL |");
    assert_eq!(
        lines[4],
        "| 2 | a\\|b\\\\c | line one rm -rf / [2J 31m end |"
    );
    assert!(lines[5].ends_with("… |   |"), "{}", lines[5]);
    assert!(lines[5].chars().count() < CELL_CHARS + 20);
    // Nothing that a terminal reads as a key or a command survives, whatever the cell held.
    assert!(table
        .chars()
        .all(|letter| letter == '\n' || !letter.is_control()));
    assert_eq!(clean("\u{1b}]0;title\u{7}\r", 50), "]0;title");
}

#[test]
fn the_shown_rows_go_to_the_prompt_unsent_and_stop_at_fifty() {
    let _one = lock();
    let mut seed = String::from("CREATE TABLE Big(Id INTEGER PRIMARY KEY, Name TEXT);");
    for id in 1..=60 {
        seed.push_str(&format!("INSERT INTO Big VALUES({id}, 'row {id}');"));
    }
    let file = sqlite("beside-put", &seed);
    let mut app = new_app();
    send(&mut app, DbMsg::Load);
    add_connection(&mut app, "Sales", &file, false);
    app.layout = Layout::Grid;
    app.panes.push(agent(7));
    beside(&mut app, BesideMsg::Open);
    send(&mut app, DbMsg::OpenTable("Big".into(), false));
    app.unsent.clear();

    beside(&mut app, BesideMsg::Put);
    let texts = pasted(&app);
    assert_eq!(texts.len(), 1, "typed once into the only agent session");
    let first = texts[0].lines().next().unwrap_or_default();
    assert_eq!(
        first,
        "From the Sales database, table Big (first 50 of 60 rows):"
    );
    assert_eq!(texts[0].lines().count(), 53);
    assert!(
        !app.unsent
            .iter()
            .any(|message| matches!(message, Message::Input { .. })),
        "nothing presses Enter for the person"
    );
    let note = app.db.active_doc().and_then(|doc| doc.note.clone());
    assert!(
        note.as_deref()
            .is_some_and(|note| note.contains("first 50 of 60 rows")),
        "{note:?}"
    );

    // Selected rows go alone: the second, then with Shift up to the fourth.
    app.unsent.clear();
    let order = app.db.active_doc().expect("open").grid.order.clone();
    grid(&mut app, GridMsg::SelectRow(order[1]));
    app.modifiers = iced::keyboard::Modifiers::SHIFT;
    grid(&mut app, GridMsg::SelectRow(order[3]));
    app.modifiers = iced::keyboard::Modifiers::empty();
    beside(&mut app, BesideMsg::Put);
    let texts = pasted(&app);
    assert!(texts[0].starts_with("From the Sales database, table Big (3 rows):"));
    assert!(texts[0].ends_with("| 2 | row 2 |\n| 3 | row 3 |\n| 4 | row 4 |"));
    grid(&mut app, GridMsg::ClearRows);
    assert!(app.db.active_doc().expect("open").grid.selected.is_empty());

    // With two agent sessions the person is asked which one.
    app.panes.push(agent(8));
    app.unsent.clear();
    beside(&mut app, BesideMsg::Put);
    assert!(pasted(&app).is_empty());
    assert_eq!(app.db.menu, Some(dawsha_desktop::app::DbMenu::Put));
}

#[test]
fn unsaved_changes_are_asked_about_before_they_are_written_or_lost() {
    let _one = lock();
    let (mut app, file) = ready("beside-leave");
    app.layout = Layout::Grid;
    beside(&mut app, BesideMsg::Open);
    assert!(app.db_beside.is_some());
    assert!(app.settings.sessions.db_pane.open);
    send(&mut app, DbMsg::OpenTable("Customers".into(), false));
    paste(&mut app, 0, 1, "Hannah B.");
    grid(&mut app, GridMsg::Commit);

    // Closing names what would be lost and keeps the pane until the person agrees.
    beside(&mut app, BesideMsg::Close);
    assert_eq!(app.db.confirm, Some(DbConfirm::ClosePane));
    send(&mut app, DbMsg::Answer(false));
    assert!(app.db_beside.is_some());
    assert_eq!(app.db.active_doc().expect("open").pending(), 1);

    // Another table asks too.
    beside(
        &mut app,
        BesideMsg::Show(dawsha_desktop::app::PaneTarget::Table("Orders".into())),
    );
    assert!(matches!(app.db.confirm, Some(DbConfirm::PaneSwitch { .. })));
    send(&mut app, DbMsg::Answer(false));

    // Save asks first, and writes only after the answer.
    grid(&mut app, GridMsg::Save);
    assert!(matches!(app.db.confirm, Some(DbConfirm::Save { .. })));
    let name = |file| read(file, "SELECT FullName FROM Customers WHERE CustomerId=1")[0][0].clone();
    assert_eq!(name(&file), json!("Hannah Becker"));
    send(&mut app, DbMsg::Answer(true));
    assert_eq!(name(&file), json!("Hannah B."));

    // With nothing pending the pane closes at once, and the choice is remembered.
    beside(&mut app, BesideMsg::Close);
    assert!(app.db_beside.is_none());
    assert!(!app.settings.sessions.db_pane.open);
}

#[test]
fn the_pane_is_remembered_and_an_old_settings_file_still_loads() {
    let old = Map::new();
    let prefs = dawsha_desktop::sessions_prefs::read(&old);
    assert!(!prefs.db_pane.open);
    assert_eq!(prefs.db_pane.width, 640.0);
    assert!(!prefs.db_pane.left);

    let mut settings = Settings::default();
    settings.sessions.db_pane.open = true;
    settings.sessions.db_pane.width = 512.0;
    settings.sessions.db_pane.left = true;
    let mut saved = Map::new();
    dawsha_desktop::sessions_prefs::write(&settings.sessions, &mut saved);
    assert_eq!(
        dawsha_desktop::sessions_prefs::read(&saved).db_pane,
        settings.sessions.db_pane
    );
    let wild = json!({"databasePane": {"open": true, "width": 99999, "side": 4}});
    let wild = dawsha_desktop::sessions_prefs::read(wild.as_object().expect("object"));
    assert_eq!((wild.db_pane.width, wild.db_pane.left), (900.0, false));

    let mut app = App::new(None, String::new(), settings);
    app.settings_file = None;
    let pane = app.db_beside.clone().expect("restored open");
    assert_eq!((pane.width, pane.left), (512.0, true));
    assert!(app.panes.is_empty(), "the pane is never a session");
}

#[test]
fn keys_stay_in_the_pane_until_a_terminal_is_pressed() {
    use iced::keyboard::{key, Event, Key, Location, Modifiers};
    let _one = lock();
    let (mut app, _file) = ready("beside-keys");
    app.layout = Layout::Grid;
    app.panes.push(agent(7));
    let press = |key: Key, text: &str| {
        Msg::Key(Event::KeyPressed {
            modified_key: key.clone(),
            key,
            physical_key: key::Physical::Unidentified(key::NativeCode::Unidentified),
            location: Location::Standard,
            modifiers: Modifiers::empty(),
            text: Some(text.into()),
            repeat: false,
        })
    };
    let typed = |app: &mut App| {
        app.unsent.clear();
        for message in [
            press(Key::Named(key::Named::Enter), "\r"),
            press(Key::Named(key::Named::Escape), "\u{1b}"),
            press(Key::Named(key::Named::Tab), "\t"),
            press(Key::Character("y".into()), "y"),
        ] {
            let _ = update(app, message);
        }
        app.unsent
            .iter()
            .filter(|message| matches!(message, Message::Input { .. }))
            .count()
    };
    assert!(typed(&mut app) > 0, "the terminal has the keyboard first");
    beside(&mut app, BesideMsg::Open);
    assert_eq!(typed(&mut app), 0, "nothing typed in the pane reaches it");
    let _ = update(&mut app, Msg::Focus(0));
    assert!(typed(&mut app) > 0, "a press on the terminal gives it back");
}

#[test]
fn rows_are_stale_once_an_agent_ran_a_tool_or_ended_its_turn_after_them() {
    let read = Some((1, Instant::now()));
    let seen = |working, running| vec![(7_u64, "Claude Code".to_owned(), working, running)];
    let mut watch = DbWatch::default();
    assert_eq!(
        db_watch_judge(&mut watch, read, &seen(true, false)),
        None,
        "new rows start clean"
    );
    assert_eq!(
        db_watch_judge(&mut watch, read, &seen(false, false)),
        None,
        "it was working before"
    );
    assert_eq!(db_watch_judge(&mut watch, read, &seen(true, false)), None);
    assert_eq!(
        db_watch_judge(&mut watch, read, &seen(false, false)),
        Some("Claude Code".to_owned()),
        "a turn that began after the rows were read has ended"
    );
    assert_eq!(
        db_watch_judge(&mut watch, read, &seen(true, true)),
        Some("Claude Code".to_owned()),
        "a tool is running"
    );
    let again = Some((1, Instant::now() + std::time::Duration::from_secs(1)));
    assert_eq!(
        db_watch_judge(&mut watch, again, &seen(true, true)),
        None,
        "read again"
    );
}
