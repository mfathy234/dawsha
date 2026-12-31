//! Drives the Databases screen through its real messages over temporary SQLite files.
#![allow(dead_code)]

use dawsha_db::sqlite_client::SqliteClient;
use dawsha_desktop::app::{self, App, DbMsg, GridMsg, Msg};
use dawsha_desktop::settings::Settings;
use iced::futures::StreamExt;
use std::collections::VecDeque;
use std::path::PathBuf;
use std::sync::{Mutex, MutexGuard};

static ONE: Mutex<()> = Mutex::new(());

/// The data folder of this test run, which must be the test home.
pub fn data_dir() -> PathBuf {
    let dir = dawsha_supervisor::paths::data_dir();
    assert!(
        dir.to_string_lossy().contains("test-home"),
        "tests must not touch the real data folder: {}",
        dir.display()
    );
    dir
}

/// Holds the shared data folder and empties its database files.
pub fn lock() -> MutexGuard<'static, ()> {
    let guard = ONE
        .lock()
        .unwrap_or_else(std::sync::PoisonError::into_inner);
    #[cfg(target_os = "macos")]
    crate::keychain_support::ready();
    let dir = data_dir();
    let entries = std::fs::read_dir(&dir).into_iter().flatten().flatten();
    for entry in entries {
        let name = entry.file_name().to_string_lossy().to_lowercase();
        let ours = ["db-", "database", "connection", "quer"]
            .iter()
            .any(|part| name.contains(part));
        if ours && entry.path().is_file() {
            std::fs::remove_file(entry.path()).expect("test data file is removed");
        }
    }
    guard
}

pub fn home() -> PathBuf {
    let home = std::env::var_os("USERPROFILE").expect("test home");
    let home = std::path::absolute(home).expect("absolute");
    assert!(home.to_string_lossy().contains("test-home"));
    std::fs::create_dir_all(&home).expect("test home is created");
    home
}

/// A fresh SQLite file in the test home, seeded with `sql`.
pub fn sqlite(label: &str, sql: &str) -> PathBuf {
    let path = home().join(format!("db-{label}-{}.sqlite", std::process::id()));
    match std::fs::remove_file(&path) {
        Err(error) if error.kind() != std::io::ErrorKind::NotFound => panic!("{error}"),
        _ => {}
    }
    let client = SqliteClient::open(&path, false).expect("opens");
    client.execute_batch(sql).expect("seeds");
    path
}

pub const SEED: &str = "CREATE TABLE Customers(CustomerId INTEGER PRIMARY KEY, FullName TEXT NOT NULL, Email TEXT UNIQUE, CreditLimit DECIMAL(10,2));
CREATE TABLE Orders(OrderId INTEGER PRIMARY KEY, CustomerId INTEGER);
INSERT INTO Customers VALUES(1,'Hannah Becker','h@x.example',1200.50),(2,'Ahmed Samir','a@x.example',NULL),(3,'ليلى الحداد','l@x.example',5);";

pub fn new_app() -> App {
    let mut app = App::new(None, String::new(), Settings::default());
    app.settings_file = None;
    app
}

/// Runs a task and everything its answers start, as the window would.
pub fn drive(app: &mut App, task: iced::Task<Msg>) {
    let runtime = tokio::runtime::Builder::new_current_thread()
        .enable_all()
        .build()
        .expect("runtime");
    let mut queue = VecDeque::from([task]);
    while let Some(task) = queue.pop_front() {
        let Some(mut stream) = iced_runtime::task::into_stream(task) else {
            continue;
        };
        while let Some(action) = runtime.block_on(stream.next()) {
            if let iced_runtime::Action::Output(message @ Msg::Databases(_)) = action {
                queue.push_back(app::update(app, message));
            }
        }
    }
}

/// Sends a message and returns its work without running it.
pub fn start(app: &mut App, message: DbMsg) -> iced::Task<Msg> {
    app::update(app, Msg::Databases(message))
}

pub fn send(app: &mut App, message: DbMsg) {
    let task = start(app, message);
    drive(app, task);
}

pub fn grid(app: &mut App, message: GridMsg) {
    send(app, DbMsg::Grid(message));
}

/// Saves a SQLite connection through the dialog.
pub fn add_connection(app: &mut App, name: &str, file: &std::path::Path, read_only: bool) {
    send(app, DbMsg::OpenForm);
    send(app, DbMsg::Field("engine", "sqlite".into()));
    send(app, DbMsg::Field("name", name.into()));
    send(app, DbMsg::Field("file", file.display().to_string()));
    send(app, DbMsg::Toggle("read_only", read_only));
    send(app, DbMsg::Save);
    assert!(
        !app.db.connection_dialog_open,
        "save failed: {}",
        app.db.status
    );
}

/// An app with one saved connection on the seeded file, its tables read.
pub fn ready(label: &str) -> (App, PathBuf) {
    let file = sqlite(label, SEED);
    let mut app = new_app();
    send(&mut app, DbMsg::Load);
    add_connection(&mut app, "Sales", &file, false);
    (app, file)
}

pub fn paste(app: &mut App, row: usize, column: usize, text: &str) {
    use iced::widget::text_editor::{Action, Edit};
    grid(app, GridMsg::Edit(row, column));
    grid(app, GridMsg::CellText(Action::SelectAll));
    let edit = if text.is_empty() {
        Edit::Delete
    } else {
        Edit::Paste(std::sync::Arc::new(text.to_owned()))
    };
    grid(app, GridMsg::CellText(Action::Edit(edit)));
    grid(app, GridMsg::Commit);
}

/// One value read straight from the file.
pub fn read(file: &std::path::Path, sql: &str) -> Vec<Vec<serde_json::Value>> {
    use dawsha_db::types::{Driver, RunOptions};
    let client = SqliteClient::open(file, true).expect("opens");
    let options = RunOptions {
        max_rows: 50,
        timeout_ms: 2000,
        read_only: true,
    };
    client.query(sql, options).expect("reads").rows
}
