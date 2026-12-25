//! What an agent's call puts in the database pane, and what became of it.

use super::{answer, answer as say, read, Call, Connection, DbAgents, Op, HELD};
use crate::app::db::{beside, messages, run, DbOp, DbPayload, Doc, DocKind};
use crate::app::{App, Msg};
use dawsha_cli::Reply;
use dawsha_core::ids::SessionId;
use dawsha_db::types::Engine;
use dawsha_db::{agent_read, sql_policy};
use iced::Task;
use serde_json::{json, Value};
use std::sync::mpsc::Sender;
use std::time::{Duration, Instant};

/// The person counts as typing in the pane for this long after a key.
const TYPING: Duration = Duration::from_secs(15);
const WATCHES_PER_PANE: usize = 20;
const UNSAVED: &str = "The database pane shows another connection where the person has unsaved work or a query of their own, so it was not switched. Ask them to save or close those tabs, or to open the connection themselves.";
const BUSY_TYPING: &str =
    "It is in a new tab. The person is typing, so it was not brought to the front.";

#[derive(Debug, Clone, PartialEq)]
enum State {
    /// Put in the pane for the person to run.
    Written,
    /// Asked to run, and waits for the person.
    Waiting {
        changes: bool,
    },
    Running,
    ReadOnly,
    Declined,
    Done(Value),
    Failed(String),
}

#[derive(Debug)]
pub(super) struct Watch {
    pub(super) id: u64,
    session: SessionId,
    pub(super) agent: &'static str,
    pub(super) connection: Connection,
    doc: u64,
    pub(super) title: String,
    state: State,
    /// The statement as the agent wrote it.
    wrote: String,
    reply: Option<Sender<Reply>>,
    since: Instant,
}

impl DbAgents {
    pub(super) fn waiting(&self) -> impl Iterator<Item = (&Watch, bool)> {
        self.watches.iter().filter_map(|watch| match watch.state {
            State::Waiting { changes } => Some((watch, changes)),
            _ => None,
        })
    }
}

pub(super) fn sessions(state: &DbAgents) -> impl Iterator<Item = SessionId> + '_ {
    state.waiting().map(|(watch, _)| watch.session)
}

fn engine(name: &str) -> Engine {
    match name {
        "postgres" => Engine::Postgres,
        "mysql" => Engine::Mysql,
        "sqlserver" => Engine::SqlServer,
        "mongodb" => Engine::MongoDb,
        _ => Engine::Sqlite,
    }
}

/// Whether the statement of a tab an agent made is one the person should confirm, though the write policy reads it.
pub(in crate::app::db) fn doubtful(app: &App, doc: u64, sql: &str) -> bool {
    app.db.agents.watches.iter().any(|watch| watch.doc == doc)
        && !app.db.read_only()
        && !agent_read::runs_without_asking(engine(app.db.engine()), sql)
}

/// Whether leaving the shown connection would lose something of the person's.
fn has_work(app: &App, session: SessionId) -> bool {
    let finished = |doc: &Doc| {
        app.db.agents.watches.iter().any(|watch| {
            watch.doc == doc.id
                && watch.session == session
                && watch.wrote == doc.editor.text().trim()
                && matches!(watch.state, State::Done(_) | State::Failed(_))
        })
    };
    app.db.confirm.is_some()
        || app.db.save_dialog.is_some()
        || app.db.docs.iter().any(|doc| {
            let typed = matches!(doc.kind, DocKind::Query { .. })
                && !doc.editor.text().trim().is_empty()
                && !finished(doc);
            typed || doc.unsaved() > 0 || doc.grid.editing.is_some() || doc.running.is_some()
        })
}

/// Makes the pane show this connection, unless that would lose something.
fn bring(app: &mut App, call: &Call, id: &str) -> Result<Task<Msg>, String> {
    let known = app.db.connections.iter().any(|c| c["id"] == id);
    if !app.db.loaded || !known {
        app.db.connections = call.records.clone();
        app.db.loaded = true;
    }
    if app.db.selected == id {
        return Ok(Task::none());
    }
    if has_work(app, call.session) {
        return Err(UNSAVED.into());
    }
    Ok(messages::switch(app, id.to_string()))
}

fn typing(app: &App) -> bool {
    app.db.agents.typed.is_some_and(|at| at.elapsed() < TYPING)
        || app
            .db
            .active_doc()
            .is_some_and(|doc| doc.grid.editing.is_some())
}

fn add_query(app: &mut App, sql: &str, title: &str, catalog: String) -> (u64, String, bool) {
    let before = app.db.active;
    let typing = typing(app) && before.is_some();
    let id = app.db.new_query(sql);
    let engine = app.db.engine().to_string();
    let mut shown = String::new();
    if let Some(doc) = app.db.doc_mut(id) {
        doc.catalog = catalog;
        doc.label = Some(title.to_string()).filter(|title| !title.is_empty());
        shown = doc.title(&engine);
    }
    if typing {
        app.db.active = before;
    }
    (id, shown, typing)
}

/// Puts an agent's statement in the pane as its own tab, and runs it when it was asked to and only reads.
pub(super) fn query(
    app: &mut App,
    mut call: Box<Call>,
    connection: Connection,
    sql: &str,
    title: &str,
    run_it: bool,
) -> Task<Msg> {
    let switched = match bring(app, &call, &connection.id) {
        Ok(task) => task,
        Err(why) => {
            answer(app, call.reply.take(), Err(why));
            return Task::none();
        }
    };
    let opened = beside::open(app, false);
    let catalog = read::catalog(app, &connection.id);
    let (doc, title, typing) = add_query(app, sql, title, catalog);
    let writes = sql_policy::is_write_statement(sql);
    let state = if !run_it {
        State::Written
    } else if agent_read::runs_without_asking(engine(&connection.engine), sql) {
        State::Running
    } else if writes && connection.read_only {
        State::ReadOnly
    } else {
        State::Waiting { changes: writes }
    };
    let ran = if state == State::Running {
        run::send(
            app,
            DbOp::AgentRead {
                sql: sql.to_string(),
            },
            Some(doc),
        )
    } else {
        Task::none()
    };
    let mut watch = Watch {
        id: app.db.agents.number(),
        session: call.session,
        agent: call.agent,
        connection,
        doc,
        title,
        state,
        wrote: sql.to_string(),
        reply: call.reply.take(),
        since: Instant::now(),
    };
    if watch.state != State::Running {
        let mut told = describe(&watch);
        if typing {
            told["note"] = BUSY_TYPING.into();
        }
        say(app, watch.reply.take(), Ok(told));
    }
    keep(&mut app.db.agents, watch);
    super::mark_waiting(app);
    Task::batch([switched, opened, ran])
}

fn keep(state: &mut DbAgents, watch: Watch) {
    let session = watch.session;
    state.watches.push(watch);
    let held = state
        .watches
        .iter()
        .filter(|w| w.session == session)
        .count();
    if held > WATCHES_PER_PANE {
        if let Some(at) = state.watches.iter().position(|w| w.session == session) {
            state.watches.remove(at);
        }
    }
    state.revision += 1;
}

/// Opens a table in the pane.
pub(super) fn table(
    app: &mut App,
    mut call: Box<Call>,
    connection: Connection,
    found: read::Found,
) -> Task<Msg> {
    let switched = match bring(app, &call, &connection.id) {
        Ok(task) => task,
        Err(why) => {
            answer(app, call.reply.take(), Err(why));
            return Task::none();
        }
    };
    let opened = beside::open(app, false);
    let catalog = read::catalog(app, &connection.id);
    let before = app.db.active;
    let typing = typing(app) && before.is_some();
    let held = app
        .db
        .docs
        .iter()
        .find(|doc| doc.is_table(&found.schema, &found.table, &catalog))
        .map(|doc| doc.id);
    let mut loaded = Task::none();
    let id = held.unwrap_or_else(|| {
        let id = app.db.next_doc;
        let mut doc = Doc::table(id, &connection.id, &catalog, &found.schema, &found.table);
        doc.keep = true;
        app.db.push_doc(doc);
        let (schema, table) = (found.schema.clone(), found.table.clone());
        loaded = run::send(app, DbOp::Preview { schema, table }, Some(id));
        id
    });
    app.db.active = if typing { before } else { Some(id) };
    app.db.agents.revision += 1;
    let mut told = json!({ "opened": found.table });
    if typing {
        told["note"] = BUSY_TYPING.into();
    }
    answer(app, call.reply.take(), Ok(told));
    Task::batch([switched, opened, loaded])
}

/// What a session is told about one of its queries.
fn describe(watch: &Watch) -> Value {
    let (state, next) = match &watch.state {
        State::Written => (
            "in the pane, not run",
            "The person reads it and runs it. Read the outcome with db_result.",
        ),
        State::Waiting { changes: true } => (
            "waiting for the person",
            "It changes data, so only the person can run it. Do not try another way. Read the outcome with db_result.",
        ),
        State::Waiting { changes: false } => (
            "waiting for the person",
            "It is not certainly a plain read, so only the person can run it. Read the outcome with db_result.",
        ),
        State::Running => ("running", "Read the outcome with db_result."),
        State::ReadOnly => (
            "not run",
            "This connection is read only, so a statement that changes data is never run.",
        ),
        State::Declined => ("declined", "The person removed it from the pane."),
        State::Done(_) => ("done", ""),
        State::Failed(_) => ("failed", ""),
    };
    let mut told = json!({ "state": state, "title": watch.title });
    if !next.is_empty() {
        told["next"] = next.into();
    }
    match &watch.state {
        State::Done(outcome) => {
            for (key, value) in outcome.as_object().into_iter().flatten() {
                told[key.as_str()] = value.clone();
            }
        }
        State::Failed(error) => told["error"] = error.clone().into(),
        _ => {}
    }
    told
}

/// Records what a statement an agent put in the pane came to. `said_by_database` is true when the error is about the
/// statement, not about reaching the server.
pub(in crate::app::db) fn ran(
    app: &mut App,
    doc: u64,
    op: &DbOp,
    outcome: &Result<DbPayload, String>,
    said_by_database: bool,
) {
    let Some(at) = app.db.agents.watches.iter().position(|watch| {
        watch.doc == doc
            && matches!(
                (op, &watch.state),
                (DbOp::AgentRead { .. }, State::Running)
                    | (DbOp::Query { .. }, State::Written | State::Waiting { .. })
            )
    }) else {
        return;
    };
    let watch = &app.db.agents.watches[at];
    let mut state = match outcome {
        Ok(DbPayload::Query(result, _)) => State::Done(super::answer::rows(result)),
        Err(error) if said_by_database => {
            State::Failed(super::answer::scrub(error, &watch.connection.hidden))
        }
        _ => State::Failed(
            "The statement did not run. The person sees why in the database pane.".into(),
        ),
    };
    if let (DbOp::Query { sql, .. }, State::Done(value)) = (op, &mut state) {
        if sql.trim() != watch.wrote {
            value["changedByPerson"] = true.into();
        }
    }
    let watch = &mut app.db.agents.watches[at];
    watch.state = state;
    let reply = watch.reply.take();
    let told = describe(watch);
    app.db.agents.revision += 1;
    say(app, reply, Ok(told));
}

/// The rows the person selected in a document of the pane. A hook: the pane has no selection of whole rows yet.
pub(crate) fn selected_rows(_app: &App, _doc: u64) -> Option<(Vec<String>, Vec<Vec<Value>>)> {
    None
}

pub(super) fn result(app: &App, session: SessionId, folder: &str) -> Value {
    let state = &app.db.agents;
    let mut told = state
        .watches
        .iter()
        .rev()
        .find(|watch| watch.session == session)
        .map_or_else(|| json!({ "state": "no query yet" }), describe);
    let of_others = |doc: u64| {
        state
            .watches
            .iter()
            .any(|watch| watch.doc == doc && watch.session != session)
    };
    let selected = app
        .db
        .active_doc()
        .filter(|doc| !of_others(doc.id))
        .filter(|doc| super::ask::allowed(app, session, folder, &doc.connection))
        .and_then(|doc| selected_rows(app, doc.id));
    if let Some((columns, rows)) = selected {
        told["selected"] = super::answer::bounded(&columns, &rows, false);
    }
    told
}

/// The saved connections and what the pane shows, without anything that says where they are.
pub(super) fn connections(app: &App, call: &Call) -> Value {
    debug_assert!(call.op == Op::Connections);
    let access = |id: &str| {
        if super::ask::allowed(app, call.session, &call.folder, id) {
            "allowed"
        } else if app
            .db
            .agents
            .denied
            .contains(&(call.session, id.to_string()))
        {
            "denied"
        } else {
            "the person is asked at first use"
        }
    };
    let list: Vec<Value> = call
        .records
        .iter()
        .map(|record| {
            let connection = Connection::of(record);
            json!({
                "id": connection.id, "name": connection.name, "engine": connection.engine,
                "readOnly": connection.read_only, "access": access(&connection.id),
            })
        })
        .collect();
    let mut told = json!({ "connections": list });
    let shown = call.records.iter().find(|r| r["id"] == app.db.selected);
    if let Some(record) = shown.filter(|_| beside::shown(app)) {
        let mut pane = json!({ "connection": record["name"] });
        let mine = app
            .db
            .active_doc()
            .filter(|_| access(&app.db.selected) == "allowed");
        if let Some(doc) = mine.filter(|doc| matches!(doc.kind, DocKind::Table { .. })) {
            pane["table"] = doc.title(app.db.engine()).into();
        }
        told["pane"] = pane;
    }
    told
}

fn position(app: &App, id: u64) -> Option<(usize, u64)> {
    app.db
        .agents
        .watches
        .iter()
        .position(|watch| watch.id == id && matches!(watch.state, State::Waiting { .. }))
        .map(|at| (at, app.db.agents.watches[at].doc))
}

/// The person pressed Run on the strip. A statement that writes still asks in the usual dialog.
pub(super) fn run(app: &mut App, id: u64) -> Task<Msg> {
    let Some((_, doc)) = position(app, id) else {
        return Task::none();
    };
    messages::leave_cell(app);
    let Some(sql) = app
        .db
        .doc_mut(doc)
        .filter(|doc| doc.running.is_none())
        .map(|doc| doc.editor.text().trim().to_string())
    else {
        return Task::none();
    };
    app.db.active = Some(doc);
    if sql.is_empty() {
        return Task::none();
    }
    messages::start(app, doc, sql)
}

pub(super) fn remove(app: &mut App, id: u64) -> Task<Msg> {
    let Some((at, doc)) = position(app, id) else {
        return Task::none();
    };
    app.db.close_doc(doc);
    app.db.agents.watches[at].state = State::Declined;
    app.db.agents.revision += 1;
    Task::none()
}

/// Brings a waiting query in front of the person, who pressed for it.
pub(super) fn show(app: &mut App, id: u64) -> Task<Msg> {
    let Some((_, doc)) = position(app, id) else {
        return Task::none();
    };
    messages::leave_cell(app);
    app.db.active = Some(doc);
    let opened = beside::open(app, true);
    if beside::shown(app) {
        return opened;
    }
    let moved = crate::app::update(app, Msg::SetLayout(crate::app::Layout::Databases));
    Task::batch([opened, moved])
}

pub(super) fn tick(app: &mut App) {
    let docs: Vec<u64> = app.db.docs.iter().map(|doc| doc.id).collect();
    let mut late = Vec::new();
    for watch in &mut app.db.agents.watches {
        let open = matches!(
            watch.state,
            State::Written | State::Waiting { .. } | State::Running
        );
        let closed = open && !docs.contains(&watch.doc);
        if closed {
            watch.state = State::Declined;
            app.db.agents.revision += 1;
        }
        if closed || watch.since.elapsed() >= HELD {
            if let Some(reply) = watch.reply.take() {
                late.push((reply, describe(watch)));
            }
        }
    }
    for (reply, told) in late {
        answer(app, Some(reply), Ok(told));
    }
}

pub(super) fn pane_gone(app: &mut App, session: SessionId) {
    let (gone, kept): (Vec<Watch>, Vec<Watch>) = std::mem::take(&mut app.db.agents.watches)
        .into_iter()
        .partition(|watch| watch.session == session);
    app.db.agents.watches = kept;
    for watch in gone {
        if watch.state == State::Running {
            let running = app.db.doc_mut(watch.doc).and_then(|doc| doc.running);
            if let Some(request) = running {
                crate::app::db::worker::cancel(request);
            }
        }
        answer(app, watch.reply, Err(super::GONE.into()));
    }
}
