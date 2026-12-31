//! The quick choice of a server and a database, opened from the name in the pane's header. Another server is only
//! connected to when the person opens it here, and reading its list changes nothing the pane shows.

use super::run::send;
use super::{Confirm, DbMenu, DbMsg, DbOp, DbPayload, DbState, Tag};
use crate::app::{change_settings, App, Msg};
use iced::widget::{operation, scrollable::AbsoluteOffset, Id};
use iced::Task;
use std::collections::HashMap;

/// The search field of the popup.
pub const PICK_FIELD: &str = "db-pick";
/// The list of the popup.
pub const PICK_LIST: &str = "db-pick-list";
/// The height of one line of the list.
pub const PICK_ROW: f32 = 30.0;
/// The most height the list takes.
pub const PICK_HEIGHT: f32 = 360.0;

/// Something that can be chosen.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum PickRow {
    /// A saved server, by id.
    Server(String),
    /// A database of a server.
    Database(String, String),
}

/// What is known of one server's databases.
#[derive(Debug, Default)]
struct Listing {
    names: Option<Vec<String>>,
    error: Option<String>,
    /// The request being waited for; 0 when there is none.
    request: u64,
}

/// The state of the popup.
#[derive(Debug, Default)]
pub struct Pick {
    /// What was typed.
    pub query: String,
    /// The row the keyboard is on.
    pub lit: Option<PickRow>,
    open: Vec<String>,
    listed: HashMap<String, Listing>,
}

/// One line of the popup.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum PickLine {
    /// A server or a database. `open` is `None` for what has nothing under it; `hits` are the matched characters.
    Row {
        row: PickRow,
        name: String,
        engine: String,
        open: Option<bool>,
        current: bool,
        hits: Vec<usize>,
    },
    /// The server above is being asked.
    Reading,
    /// The server above did not answer.
    Failed { id: String, error: String },
    /// The server above has no database to show.
    Empty,
}

/// What a person does in the popup.
#[derive(Debug, Clone)]
pub enum PickMsg {
    /// Open it, or close it again.
    Toggle,
    /// The text changed.
    Query(String),
    /// The arrow keys: true moves down.
    Step(bool),
    /// Enter.
    Enter,
    /// A row was pressed.
    Press(PickRow),
    /// Ask a server again.
    Retry(String),
}

fn engine_of<'a>(db: &'a DbState, id: &str) -> &'a str {
    db.connections
        .iter()
        .find(|c| c["id"] == id)
        .and_then(|c| c["engine"].as_str())
        .unwrap_or_default()
}

/// Whether a connection of this engine is opened on one database at a time.
pub(super) fn per_database(engine: &str) -> bool {
    matches!(engine, "sqlserver" | "postgres" | "redis")
}

/// The database in use; empty for a SQLite file.
pub(crate) fn current_database(db: &DbState) -> &str {
    match db.engine() {
        engine if per_database(engine) => &db.selected_database,
        "mysql" | "mongodb" => &db.schema,
        _ => "",
    }
}

/// The characters of `name` that `query` matches; `None` when it does not.
fn hits(name: &str, query: &str) -> Option<Vec<usize>> {
    let plain = |text: &str| -> Vec<char> {
        text.chars()
            .map(|c| c.to_lowercase().next().unwrap_or(c))
            .collect()
    };
    let (name, query) = (plain(name), plain(query.trim()));
    if query.is_empty() {
        return Some(Vec::new());
    }
    let at = name.windows(query.len()).position(|part| part == query)?;
    Some((at..at + query.len()).collect())
}

/// The lines to show for what was typed.
pub fn pick_lines(db: &DbState) -> Vec<PickLine> {
    let pick = &db.pick;
    let typed = !pick.query.trim().is_empty();
    let mut lines = Vec::new();
    for value in &db.connections {
        let id = value["id"].as_str().unwrap_or_default();
        let name = value["name"].as_str().unwrap_or("Connection");
        let engine = value["engine"].as_str().unwrap_or_default();
        let own = hits(name, &pick.query);
        let open = pick.open.iter().any(|o| o == id);
        let listing = pick.listed.get(id);
        let names = listing.and_then(|l| l.names.as_deref()).unwrap_or_default();
        let mut databases: Vec<(&String, Vec<usize>)> = Vec::new();
        if typed {
            databases.extend(
                names
                    .iter()
                    .filter_map(|n| Some((n, hits(n, &pick.query)?))),
            );
        }
        if databases.is_empty() && own.is_none() {
            continue;
        }
        if databases.is_empty() && open {
            databases.extend(names.iter().map(|n| (n, Vec::new())));
        }
        let current = id == db.selected;
        lines.push(PickLine::Row {
            row: PickRow::Server(id.to_owned()),
            name: name.to_owned(),
            engine: engine.to_owned(),
            open: (engine != "sqlite").then_some(open || !databases.is_empty()),
            current,
            hits: own.unwrap_or_default(),
        });
        let none = databases.is_empty();
        for (database, hits) in databases {
            lines.push(PickLine::Row {
                row: PickRow::Database(id.to_owned(), database.clone()),
                name: database.clone(),
                engine: String::new(),
                open: None,
                current: current && database == current_database(db),
                hits,
            });
        }
        if let (true, true, Some(listing)) = (open, none, listing) {
            lines.push(if listing.request != 0 {
                PickLine::Reading
            } else if let Some(error) = listing.error.clone() {
                PickLine::Failed {
                    id: id.to_owned(),
                    error,
                }
            } else {
                PickLine::Empty
            });
        }
    }
    lines
}

fn read(app: &mut App, id: &str) -> Task<Msg> {
    let connection = id.to_owned();
    let task = send(app, DbOp::Listing { connection }, None);
    let request = app.db.request;
    let listing = app.db.pick.listed.entry(id.to_owned()).or_default();
    listing.request = request;
    listing.error = None;
    task
}

/// Puts a server's answer in the popup; an older answer is dropped.
pub(super) fn listed(app: &mut App, tag: &Tag, outcome: Result<DbPayload, String>) {
    let Some(listing) = app.db.pick.listed.get_mut(&tag.connection) else {
        return;
    };
    if listing.request != tag.request {
        return;
    }
    listing.request = 0;
    match outcome {
        Ok(DbPayload::Catalogs(names, _)) => listing.names = Some(names),
        Ok(_) => listing.error = Some("The databases could not be read.".into()),
        Err(error) => {
            listing.names = None;
            listing.error = Some(error);
        }
    }
}

/// Forgets a server whose details changed or which is gone.
pub(super) fn forget(app: &mut App, id: &str) {
    app.db.pick.listed.remove(id);
    app.db.database_by_connection.remove(id);
}

/// What the window's picture of the popup depends on.
pub(super) fn print(db: &DbState) -> impl std::fmt::Debug + '_ {
    (db.menu == Some(DbMenu::Pick)).then(|| {
        let mut listed: Vec<_> = db
            .pick
            .listed
            .iter()
            .map(|(id, l)| {
                let count = l.names.as_ref().map(Vec::len);
                (id, l.request, count, l.error.is_some())
            })
            .collect();
        listed.sort();
        listed
    })
}

fn open(app: &mut App) -> Task<Msg> {
    let id = app.db.selected.clone();
    let has_list = !matches!(app.db.engine(), "" | "sqlite");
    let known = match app.db.engine() {
        engine if per_database(engine) => app.db.database_catalogs.clone(),
        "mysql" | "mongodb" => app.db.schemas.clone(),
        _ => Vec::new(),
    };
    let pick = &mut app.db.pick;
    pick.query.clear();
    pick.lit = None;
    pick.listed.retain(|_, l| l.error.is_none());
    pick.open = if has_list {
        vec![id.clone()]
    } else {
        Vec::new()
    };
    let unknown = known.is_empty();
    if has_list && !unknown {
        let names = Some(known);
        pick.listed.insert(
            id.clone(),
            Listing {
                names,
                ..Listing::default()
            },
        );
    }
    app.db.context = None;
    app.db.menu = Some(DbMenu::Pick);
    let focus = operation::focus(Id::new(PICK_FIELD));
    if has_list && unknown {
        return Task::batch([read(app, &id), focus]);
    }
    focus
}

fn rows(db: &DbState) -> Vec<PickRow> {
    pick_lines(db)
        .into_iter()
        .filter_map(|line| match line {
            PickLine::Row { row, .. } => Some(row),
            _ => None,
        })
        .collect()
}

fn step(app: &mut App, down: bool) -> Task<Msg> {
    let rows = rows(&app.db);
    let at = |wanted: &PickRow| rows.iter().position(|row| row == wanted);
    let next = match app.db.pick.lit.as_ref().and_then(at) {
        Some(index) if down => (index + 1).min(rows.len() - 1),
        Some(index) => index.saturating_sub(1),
        // The first press lands on what is in use.
        None => {
            let id = app.db.selected.clone();
            let database = current_database(&app.db).to_owned();
            at(&PickRow::Database(id.clone(), database))
                .or_else(|| at(&PickRow::Server(id)))
                .unwrap_or(0)
        }
    };
    app.db.pick.lit = rows.get(next).cloned();
    let line = pick_lines(&app.db).iter().position(
        |line| matches!(line, PickLine::Row { row, .. } if Some(row) == app.db.pick.lit.as_ref()),
    );
    let top = line.and_then(|line| u16::try_from(line).ok()).unwrap_or(0);
    let y = (f32::from(top) * PICK_ROW - PICK_HEIGHT / 2.0).max(0.0);
    operation::scroll_to(Id::new(PICK_LIST), AbsoluteOffset { x: 0.0, y })
}

fn search(app: &mut App, query: String) {
    app.db.pick.query = query;
    let lines = pick_lines(&app.db);
    let first = |wanted: &dyn Fn(&PickRow, &[usize]) -> bool| {
        lines.iter().find_map(|line| match line {
            PickLine::Row { row, hits, .. } if wanted(row, hits) => Some(row.clone()),
            _ => None,
        })
    };
    app.db.pick.lit = if app.db.pick.query.trim().is_empty() {
        None
    } else {
        first(&|row, hits| matches!(row, PickRow::Database(..)) && !hits.is_empty())
            .or_else(|| first(&|_, _| true))
    };
}

fn press(app: &mut App, row: PickRow) -> Task<Msg> {
    match row {
        PickRow::Database(id, database) => choose(app, id, database),
        PickRow::Server(id) if engine_of(&app.db, &id) == "sqlite" => {
            choose(app, id, String::new())
        }
        PickRow::Server(id) => {
            let focus = operation::focus(Id::new(PICK_FIELD));
            let open = &mut app.db.pick.open;
            if let Some(at) = open.iter().position(|o| *o == id) {
                open.remove(at);
                return focus;
            }
            open.push(id.clone());
            Task::batch([read(app, &id), focus])
        }
    }
}

/// Uses a database, asking first when unsaved changes would be lost.
fn choose(app: &mut App, id: String, database: String) -> Task<Msg> {
    app.db.menu = None;
    if !app.db.connections.iter().any(|c| c["id"] == id.as_str()) {
        return Task::none();
    }
    let same = id == app.db.selected && database == current_database(&app.db);
    if same && app.db.explorer_error.is_none() {
        app.db.pane.choosing = false;
        return Task::none();
    }
    app.db.hold_cells();
    if app.db.pending_changes() > 0 {
        app.db.confirm = Some(Confirm::Switch { id, database });
        return Task::none();
    }
    switch(app, id, database)
}

/// Uses a connection, and one of its databases unless `database` is empty. The tabs of another server close; on the
/// same server only the ones with changes do.
pub(super) fn switch(app: &mut App, id: String, database: String) -> Task<Msg> {
    let catalogs = app
        .db
        .pick
        .listed
        .get(&id)
        .and_then(|l| l.names.clone())
        .filter(|names| names.contains(&database));
    if id == app.db.selected {
        app.db.docs.retain(|doc| doc.unsaved() == 0);
        app.db.active = None;
        app.db.menu = None;
        app.db.reset_explorer();
    } else {
        app.db.reset_workspace();
        app.db.selected = id.clone();
    }
    if app.db_beside.is_some() {
        app.db.pane.choosing = false;
        app.db.pane.decided = true;
        let connection = id.clone();
        change_settings(app, |settings| {
            settings.sessions.db_pane.connection = connection
        });
    }
    if !database.is_empty() {
        if per_database(app.db.engine()) {
            app.db.database_by_connection.insert(id, database.clone());
            if let Some(catalogs) = catalogs {
                app.db.database_catalogs = catalogs;
                app.db.selected_database = database;
            }
        } else {
            app.db.schema = database;
        }
    }
    super::finished::open_selected(app)
}

/// Applies one action in the popup.
pub(super) fn update(app: &mut App, message: PickMsg) -> Task<Msg> {
    match message {
        PickMsg::Toggle if app.db.menu == Some(DbMenu::Pick) => app.db.menu = None,
        PickMsg::Toggle => return open(app),
        PickMsg::Query(query) => search(app, query),
        PickMsg::Step(down) => return step(app, down),
        PickMsg::Enter => {
            if let Some(row) = app.db.pick.lit.clone() {
                return press(app, row);
            }
        }
        PickMsg::Press(row) => return press(app, row),
        PickMsg::Retry(id) => return read(app, &id),
    }
    Task::none()
}

/// Whether the popup is what the keyboard is for.
pub(crate) fn pick_open(app: &App) -> bool {
    app.db.menu == Some(DbMenu::Pick) && super::beside::shown(app)
}

/// The popup's message for a key: the arrows, and Enter when the field does not have the keyboard.
pub(crate) fn pick_key(key: &iced::keyboard::Key) -> Option<Msg> {
    use iced::keyboard::key::{Key, Named};
    let message = match key {
        Key::Named(Named::ArrowUp) => PickMsg::Step(false),
        Key::Named(Named::ArrowDown) => PickMsg::Step(true),
        Key::Named(Named::Enter) => PickMsg::Enter,
        _ => return None,
    };
    Some(Msg::Databases(DbMsg::Beside(super::BesideMsg::Pick(
        message,
    ))))
}
