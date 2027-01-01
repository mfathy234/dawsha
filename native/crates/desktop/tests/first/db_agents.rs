//! What an agent can do with the databases: nothing before the person allows it, no write without their Run, and only
//! its own queries and results.
use crate::db_support;

use dawsha_cli::{PaneCredential, Reply, Request};
use dawsha_core::ids::SessionId;
use dawsha_core::message::Message;
use dawsha_core::pane_token::PaneToken;
use dawsha_core::snapshot::{Cursor, Snapshot};
use dawsha_desktop::app::{self, App, DbAgentMsg, DbConfirm, DbMsg, DbQuestion, Msg, DB_ARM_AFTER};
use dawsha_desktop::cli::handle;
use dawsha_desktop::settings::{DbGrant, Settings};
use db_support::*;
use iced::keyboard::{self, key::Named, Key, Location, Modifiers};
use iced::widget::text_editor;
use serde_json::{json, Value};
use std::sync::mpsc::{self, Receiver};

fn open_pane(app: &mut App, session: u64, command: &str) {
    let id = SessionId(session);
    let folder = home().join("shop").display().to_string();
    for message in [
        Message::Info {
            session: id,
            command: command.into(),
        },
        Message::Started {
            session: id,
            pid: 1,
            cwd: folder,
            started_at: 7,
        },
        Message::PaneToken {
            session: id,
            token: PaneToken::new([session as u8; 32]),
        },
        Message::Snapshot(Snapshot {
            session: id,
            generation: 1,
            seq: 0,
            cols: 80,
            rows: 24,
            lines: vec![String::new(); 24],
            styles: Vec::new(),
            cursor: Cursor { row: 0, col: 0 },
        }),
    ] {
        let _ = app::apply(app, message);
    }
}

fn shop(label: &str) -> (App, std::path::PathBuf) {
    let (mut app, file) = ready(label);
    open_pane(&mut app, 1, "claude");
    open_pane(&mut app, 2, "codex");
    (app, file)
}

fn ask(app: &mut App, pane: u64, args: &[&str]) -> Receiver<Reply> {
    let (sender, receiver) = mpsc::channel();
    let request = Request {
        args: args.iter().map(|word| word.to_string()).collect(),
        cwd: home().display().to_string(),
        tty: Some(false),
        pane: Some(PaneCredential {
            id: pane.to_string(),
            token: PaneToken::new([pane as u8; 32]).hex(),
        }),
    };
    let task = handle(app, request, sender);
    drive(app, task);
    receiver
}

fn told(receiver: &Receiver<Reply>) -> Value {
    let reply = receiver.try_recv().expect("a reply");
    serde_json::from_str(&reply.out).expect("JSON")
}

fn press(app: &mut App, message: DbAgentMsg) {
    send(app, DbMsg::Agent(Box::new(message)));
}

/// Presses Allow once the question has been on screen long enough.
fn allow(app: &mut App) {
    let Some(DbQuestion::Read { id, .. }) = app.db.agents.question() else {
        panic!("no question about reading");
    };
    std::thread::sleep(DB_ARM_AFTER);
    press(app, DbAgentMsg::Allow(id));
}

const NAMES: &str = "SELECT FullName FROM Customers ORDER BY CustomerId";

#[test]
fn nothing_is_read_before_the_person_allows_it() {
    let _one = lock();
    let (mut app, _file) = shop("agent-allow");
    let waiting = ask(&mut app, 1, &["db", "run", "Sales", NAMES, ""]);
    let early = waiting.try_recv().map(|reply| reply.out);
    assert!(early.is_err(), "answered before Allow: {early:?}");
    assert!(app.db.docs.is_empty());
    let Some(DbQuestion::Read { id, .. }) = app.db.agents.question() else {
        panic!("no question");
    };
    press(&mut app, DbAgentMsg::Allow(id));
    assert!(waiting.try_recv().is_err(), "a click that came too early");

    allow(&mut app);
    let answer = told(&waiting);
    assert_eq!(answer["result"]["state"], json!("done"));
    assert_eq!(answer["result"]["rows"][0][0], json!("Hannah Becker"));
    assert_eq!(app.db.docs.len(), 1);

    // The other session is still asked, and sees nothing of the first one's query.
    let other = ask(&mut app, 2, &["db", "result"]);
    assert_eq!(told(&other)["result"]["state"], json!("no query yet"));
    let tables = ask(&mut app, 2, &["db", "tables", "Sales", ""]);
    assert!(tables.try_recv().is_err());
    let list = ask(&mut app, 2, &["db", "connections"]);
    let list = told(&list).to_string();
    assert!(!list.contains(".sqlite"), "{list}");

    // A refused statement comes back with the database's words about its text only.
    let wrong = ask(
        &mut app,
        1,
        &["db", "run", "Sales", "SELECT nope FROM Customers", ""],
    );
    let wrong = told(&wrong)["result"]["error"].to_string();
    assert!(wrong.contains("no such column"), "{wrong}");
    assert!(!wrong.contains(".sqlite"), "{wrong}");
}

#[test]
fn a_write_waits_for_the_person_and_an_agent_cannot_confirm_it() {
    let _one = lock();
    let (mut app, file) = shop("agent-write");
    let first = ask(
        &mut app,
        1,
        &[
            "db",
            "run",
            "Sales",
            "UPDATE Customers SET FullName = 'x'",
            "",
        ],
    );
    allow(&mut app);
    assert_eq!(
        told(&first)["result"]["state"],
        json!("waiting for the person")
    );
    let names = read(&file, NAMES);
    assert_eq!(names[0][0], json!("Hannah Becker"));

    let Some(DbQuestion::Run { id, changes, .. }) = app.db.agents.question() else {
        panic!("no waiting query");
    };
    assert!(changes);
    press(&mut app, DbAgentMsg::Run(id));
    assert!(matches!(app.db.confirm, Some(DbConfirm::Write { .. })));
    assert_eq!(read(&file, NAMES), names);
    send(&mut app, DbMsg::Answer(true));
    let after = ask(&mut app, 1, &["db", "result"]);
    assert_eq!(told(&after)["result"]["affected"], json!(3));
}

#[test]
fn a_session_the_person_refused_is_not_asked_again() {
    let _one = lock();
    let (mut app, _file) = shop("agent-deny");
    let first = ask(&mut app, 1, &["db", "describe", "Sales", "Customers"]);
    let Some(DbQuestion::Read { id, .. }) = app.db.agents.question() else {
        panic!("no question");
    };
    press(&mut app, DbAgentMsg::Deny(id));
    assert_eq!(told(&first)["ok"], json!(false));
    let again = ask(&mut app, 1, &["db", "show", "Sales", "Customers"]);
    assert_eq!(told(&again)["ok"], json!(false));
    assert!(app.db.agents.question().is_none());
    assert!(app.db.docs.is_empty());

    // The person takes it back; Escape on the card then refuses only that once, and Enter never allows.
    let refused = app.db.agents.refused();
    app.db
        .agents
        .ask_again(refused[0].session, &refused[0].connection);
    for (key, answered) in [(Named::Enter, false), (Named::Escape, true)] {
        let asked = ask(&mut app, 1, &["db", "describe", "Sales", "Customers"]);
        let Some(DbQuestion::Read { id, .. }) = app.db.agents.question() else {
            panic!("no question");
        };
        std::thread::sleep(DB_ARM_AFTER);
        press(&mut app, DbAgentMsg::Keyboard(id, true));
        let task = app::update(&mut app, key_press(key));
        drive(&mut app, task);
        assert_eq!(asked.try_recv().is_ok(), answered, "{key:?}");
        assert!(app.db.docs.is_empty());
    }
    assert!(app.db.agents.refused().is_empty());
}

fn key_press(named: Named) -> Msg {
    Msg::Key(keyboard::Event::KeyPressed {
        key: Key::Named(named),
        modified_key: Key::Named(named),
        physical_key: keyboard::key::Physical::Unidentified(
            keyboard::key::NativeCode::Unidentified,
        ),
        location: Location::Standard,
        modifiers: Modifiers::default(),
        text: None,
        repeat: false,
    })
}

#[test]
fn what_the_person_changes_stays_theirs_and_the_tab_stays_the_agents() {
    let _one = lock();
    let (mut app, _file) = shop("agent-changed");
    let first = ask(&mut app, 1, &["db", "write", "Sales", NAMES, ""]);
    allow(&mut app);
    assert_eq!(
        told(&first)["result"]["state"],
        json!("in the pane, not run")
    );
    app.db.docs[0].editor = text_editor::Content::with_text("SELECT Email FROM Customers");
    send(&mut app, DbMsg::Run);
    let after = ask(&mut app, 1, &["db", "result"]);
    let after = told(&after)["result"].clone();
    assert_eq!(after["state"], json!("run by the person after changes"));
    assert!(after.get("rows").is_none(), "{after}");

    // Twenty tabs at most: the oldest one the person did not touch goes first.
    let kept = app.db.docs[0].id;
    for _ in 0..25 {
        let _ = ask(
            &mut app,
            1,
            &["db", "write", "Sales", "PRAGMA incremental_vacuum", ""],
        );
    }
    assert_eq!(app.db.docs.len(), 20);
    assert!(app.db.docs.iter().any(|doc| doc.id == kept));

    // The pane that wrote it is gone, and running it still asks.
    let _ = app::apply(
        &mut app,
        Message::Exit {
            session: SessionId(1),
            code: Some(0),
        },
    );
    send(&mut app, DbMsg::Run);
    assert!(matches!(app.db.confirm, Some(DbConfirm::Write { .. })));
}

#[test]
fn a_permission_does_not_follow_a_connection_to_another_place() {
    let _one = lock();
    let (mut app, _file) = shop("agent-moved");
    let first = ask(&mut app, 1, &["db", "describe", "Sales", "Customers"]);
    let Some(DbQuestion::Read { id, .. }) = app.db.agents.question() else {
        panic!("no question");
    };
    std::thread::sleep(DB_ARM_AFTER);
    press(&mut app, DbAgentMsg::Always(id));
    assert_eq!(told(&first)["ok"], json!(true));
    assert_eq!(app.settings.db_grants.len(), 1);

    let connection = app.settings.db_grants[0].connection.clone();
    let other = sqlite("agent-moved-other", SEED);
    send(&mut app, DbMsg::EditConnection(connection));
    send(&mut app, DbMsg::Field("file", other.display().to_string()));
    send(&mut app, DbMsg::Save);
    assert!(app.settings.db_grants.is_empty());
    let again = ask(&mut app, 1, &["db", "describe", "Sales", "Customers"]);
    assert!(again.try_recv().is_err(), "asked again");
    assert!(app.db.agents.question().is_some());
}

#[test]
fn an_agents_read_cannot_change_the_file_and_its_answer_is_cut() {
    let _one = lock();
    let (mut app, file) = shop("agent-readonly");
    let client = dawsha_db::sqlite_client::SqliteClient::open(&file, false).expect("opens");
    client
        .execute_batch("PRAGMA auto_vacuum = INCREMENTAL; VACUUM; CREATE TABLE Big(t TEXT); WITH RECURSIVE n(i) AS (SELECT 1 UNION ALL SELECT i + 1 FROM n WHERE i < 300) INSERT INTO Big SELECT printf('%0600d', i) FROM n; CREATE TABLE Gone(t BLOB); INSERT INTO Gone VALUES (zeroblob(100000)); DROP TABLE Gone;")
        .expect("seeds");
    drop(client);
    let before = std::fs::read(&file).expect("file");

    // The write policy reads this one as a read, and it shrinks the file.
    let vacuum = "PRAGMA incremental_vacuum";
    assert!(!dawsha_db::sql_policy::is_write_statement(
        dawsha_db::types::Engine::Sqlite,
        vacuum
    ));
    let copy = file.with_extension("copy");
    std::fs::write(&copy, &before).expect("copy");
    dawsha_db::sqlite_client::SqliteClient::open(&copy, false)
        .and_then(|client| client.execute_batch(vacuum))
        .expect("runs with writing on");
    assert_ne!(std::fs::read(&copy).expect("copy"), before);
    let first = ask(&mut app, 1, &["db", "run", "Sales", vacuum, ""]);
    allow(&mut app);
    assert_ne!(told(&first)["result"]["state"], json!("running"));
    assert_eq!(std::fs::read(&file).expect("file"), before);

    let big = ask(
        &mut app,
        1,
        &["db", "run", "Sales", "SELECT t FROM Big", ""],
    );
    let answer = told(&big);
    let rows = answer["result"]["rows"].as_array().expect("rows");
    assert!(rows.len() <= 200 && answer.to_string().len() < 70_000);
    assert_eq!(rows[0][0].as_str().expect("text").chars().count(), 501);
    assert!(answer["result"]["cut"].is_string());
}

#[test]
fn an_imported_file_cannot_let_agents_read() {
    let folder = std::env::temp_dir().join(format!("dawsha-db-grant-{}", std::process::id()));
    std::fs::create_dir_all(&folder).expect("folder");
    let path = folder.join("settings.json");
    let granted = Settings {
        db_grants: vec![DbGrant {
            connection: "c".into(),
            name: "Shop".into(),
            project: r"C:\shop".into(),
        }],
        ..Settings::default()
    };
    dawsha_desktop::settings_transfer::export_to(&path, &granted).expect("exports");
    let text = std::fs::read_to_string(&path).expect("file");
    assert!(!text.contains("dbAgentAllowed"), "{text}");

    let forged = text.replacen(
        "\"data\": {",
        "\"data\": {\"dbAgentAllowed\":[{\"connection\":\"c\",\"project\":\"C:/shop\"}],",
        1,
    );
    assert_ne!(forged, text);
    std::fs::write(&path, forged).expect("writes");
    let current = Settings::default();
    let preview =
        dawsha_desktop::settings_transfer::read_import(&path, &current).expect("imports the rest");
    let applied =
        dawsha_desktop::settings_transfer::apply_import(&current, &preview).expect("applies");
    assert!(applied.db_grants.is_empty());
    let _ = std::fs::remove_dir_all(&folder);
}

#[test]
fn a_connection_set_to_off_is_unknown_to_agents() {
    let _one = lock();
    let (mut app, _) = shop("agent-connection-off");
    let id = app.db.connections[0]["id"]
        .as_str()
        .expect("saved connection id")
        .to_owned();
    send(&mut app, DbMsg::EditConnection(id));
    send(&mut app, DbMsg::Field("agents", "off".into()));
    send(&mut app, DbMsg::Save);
    let list = ask(&mut app, 1, &["db", "connections"]);
    let list = told(&list);
    assert!(list["result"]["connections"]
        .as_array()
        .is_some_and(Vec::is_empty));
    let tables = ask(&mut app, 1, &["db", "tables", "Sales", ""]);
    assert!(told(&tables)["error"]["message"]
        .as_str()
        .is_some_and(|why| why.contains("No saved connection")));
    assert!(app.db.agents.question().is_none());
}

#[test]
fn the_form_grants_one_folder_and_a_move_forgets_the_rest() {
    let _one = lock();
    let (mut app, _) = shop("agent-form-grant");
    let id = app.db.connections[0]["id"]
        .as_str()
        .expect("saved connection id")
        .to_owned();
    let project = home().join("shop").display().to_string();
    let other = home().join("other").display().to_string();
    app.settings.db_grants = vec![
        DbGrant {
            connection: id.clone(),
            name: "Shop".into(),
            project: project.clone(),
        },
        DbGrant {
            connection: id.clone(),
            name: "Shop".into(),
            project: other,
        },
    ];
    send(&mut app, DbMsg::EditConnection(id.clone()));
    send(&mut app, DbMsg::Field("agents", "project".into()));
    send(
        &mut app,
        DbMsg::Field(
            "file",
            sqlite("agent-form-moved", SEED).display().to_string(),
        ),
    );
    send(&mut app, DbMsg::Save);
    assert_eq!(app.settings.db_grants.len(), 1);
    assert_eq!(app.settings.db_grants[0].connection, id);
    assert_eq!(app.settings.db_grants[0].project, project);

    let saved = app.settings.db_grants[0].connection.clone();
    send(&mut app, DbMsg::EditConnection(saved));
    send(&mut app, DbMsg::Field("agents", "off".into()));
    send(&mut app, DbMsg::Save);
    assert!(app.settings.db_grants.is_empty());
}

#[test]
fn a_record_cannot_grant_agents_access() {
    let _one = lock();
    let (mut app, _) = shop("agent-record-no-grant");
    let id = app.db.connections[0]["id"]
        .as_str()
        .expect("saved connection id")
        .to_owned();
    send(&mut app, DbMsg::EditConnection(id));
    send(&mut app, DbMsg::Field("agents", "allowed".into()));
    assert!(app.db.form.agents.is_ask());
    send(&mut app, DbMsg::Save);
    let read = ask(&mut app, 1, &["db", "describe", "Sales", "Customers"]);
    assert!(read.try_recv().is_err());
    assert!(matches!(
        app.db.agents.question(),
        Some(DbQuestion::Read { .. })
    ));
}

#[test]
fn untouched_other_folder_grants_stay_and_a_removed_chip_drops_only_one() {
    let _one = lock();
    let (mut app, _) = shop("agent-other-grants");
    let id = app.db.connections[0]["id"]
        .as_str()
        .expect("saved connection id")
        .to_owned();
    let first = home().join("first-other").display().to_string();
    let second = home().join("second-other").display().to_string();
    app.settings.db_grants = vec![
        DbGrant {
            connection: id.clone(),
            name: "Shop".into(),
            project: first.clone(),
        },
        DbGrant {
            connection: id.clone(),
            name: "Shop".into(),
            project: second.clone(),
        },
    ];
    send(&mut app, DbMsg::EditConnection(id.clone()));
    assert_eq!(app.db.form.agents_others, [first.clone(), second.clone()]);
    send(&mut app, DbMsg::Save);
    assert_eq!(app.settings.db_grants.len(), 2);

    send(&mut app, DbMsg::EditConnection(id.clone()));
    send(&mut app, DbMsg::Field("agents_forget", first));
    send(&mut app, DbMsg::Save);
    assert_eq!(app.settings.db_grants.len(), 1);
    assert_eq!(app.settings.db_grants[0].project, second);
}

#[test]
fn a_new_connection_can_grant_its_project() {
    let _one = lock();
    let (mut app, _) = shop("agent-new-project-grant");
    send(&mut app, DbMsg::OpenForm);
    assert!(app.db.form.agents_project.is_some());
    let file = sqlite("agent-new-shop", SEED).display().to_string();
    send(&mut app, DbMsg::Field("engine", "sqlite".into()));
    send(&mut app, DbMsg::Field("file", file));
    send(&mut app, DbMsg::Field("name", "New shop".into()));
    send(&mut app, DbMsg::Field("agents", "project".into()));
    send(&mut app, DbMsg::Save);
    let id = app
        .db
        .connections
        .iter()
        .find(|record| record["name"] == "New shop")
        .and_then(|record| record["id"].as_str())
        .expect("saved connection id");
    assert_eq!(app.settings.db_grants.len(), 1);
    assert_eq!(app.settings.db_grants[0].connection, id);
}

#[test]
fn a_removed_folder_also_ends_what_its_running_session_was_allowed() {
    let _one = lock();
    let (mut app, _file) = shop("agent-forget-live");
    let first = ask(&mut app, 1, &["db", "describe", "Sales", "Customers"]);
    let Some(DbQuestion::Read { id, .. }) = app.db.agents.question() else {
        panic!("no question");
    };
    std::thread::sleep(DB_ARM_AFTER);
    press(&mut app, DbAgentMsg::Always(id));
    assert_eq!(told(&first)["ok"], json!(true));

    // The form is opened for another project, which stays allowed.
    let shop = app.settings.db_grants[0].project.clone();
    let connection = app.settings.db_grants[0].connection.clone();
    let other = home().join("other").display().to_string();
    send(&mut app, DbMsg::EditConnection(connection));
    app.db.form.agents_project = Some(other.clone());
    app.db.form.agents_others = vec![shop.clone()];
    send(&mut app, DbMsg::Field("agents", "project".into()));
    send(&mut app, DbMsg::Field("agents_forget", shop));
    send(&mut app, DbMsg::Save);
    assert_eq!(app.settings.db_grants.len(), 1);
    assert_eq!(app.settings.db_grants[0].project, other);

    let again = ask(&mut app, 1, &["db", "describe", "Sales", "Customers"]);
    assert!(again.try_recv().is_err(), "read without asking");
    assert!(app.db.agents.question().is_some());
}
