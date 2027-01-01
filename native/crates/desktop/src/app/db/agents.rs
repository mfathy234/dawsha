//! The window's side of `dawsha-db`. A session reads a connection only after the person lets it, its statements run
//! read only, one that may write waits in the pane for the person, and it sees only what it put there itself.

mod answer;
mod ask;
mod outcome;
pub(super) mod place;
mod read;

use crate::app::{session_tools::answer as reply_to, App, Msg};
use ask::Ask;
use dawsha_cli::db_mcp::{SQL_MAX, TITLE_MAX, TOOLS};
use dawsha_cli::Reply;
use dawsha_core::ids::SessionId;
use iced::Task;
use place::Watch;
use serde_json::Value;
use std::collections::{HashMap, HashSet};
use std::sync::mpsc::Sender;
use std::time::{Duration, Instant};

pub use ask::Question;
pub use ask::Refused;
pub(crate) use ask::{forget_connection, key};
pub(super) use outcome::ran;
pub(super) use place::doubtful;

/// Allow is ignored this long after a question comes to the front, so a click meant for something else cannot answer it.
pub const ARM_AFTER: Duration = Duration::from_millis(500);
/// How long an agent's call is held for the person or the database before it is told to ask again.
const HELD: Duration = Duration::from_secs(120);

const OFF: &str = "This database tool is off. The person can turn it on under MCP in Dawsha.";
const HOW: &str = "Use the tools of the dawsha-db MCP server.";
const NO_CONNECTION: &str = "No saved connection by that name. Read them with db_connections.";
const DENIED: &str = "The person did not let this session use that connection. Do not ask again.";
const GONE: &str = "This session ended.";
const NO_SQL: &str = "MongoDB connections have no SQL. Use db_tables and db_show_table.";

/// Applies the access choice from a saved connection form.
pub(crate) fn connection_saved(app: &mut App, form: &super::ConnectionForm, id: &str, moved: bool) {
    if moved {
        forget_connection(app, id);
    }
    crate::app::prefs::change_settings(app, |settings| {
        settings.db_grants.retain(|grant| {
            grant.connection != id
                || !form
                    .agents_forget
                    .iter()
                    .any(|folder| crate::recent::same(&grant.project, folder))
        });
    });
    // What a running session was allowed goes too. The folders that stay allowed are still in the settings.
    if !form.agents_forget.is_empty() {
        app.db.agents.take_back(id);
    }
    // A permission never follows a connection to another place unless it is given again.
    let agents = if moved && !form.agents_picked && form.agents == super::AgentsChoice::Project {
        super::AgentsChoice::Ask
    } else {
        form.agents
    };
    match agents {
        super::AgentsChoice::Off => forget_connection(app, id),
        super::AgentsChoice::Ask => {
            if let Some(project) = &form.agents_project {
                crate::app::prefs::change_settings(app, |settings| {
                    settings.db_grants.retain(|grant| {
                        grant.connection != id || !crate::recent::same(&grant.project, project)
                    });
                });
            }
            app.db.agents.take_back(id);
        }
        super::AgentsChoice::Project => {
            if let Some(project) = &form.agents_project {
                let grant = crate::settings::DbGrant {
                    connection: id.to_owned(),
                    name: form.name.clone(),
                    project: project.clone(),
                };
                crate::app::prefs::change_settings(app, |settings| {
                    settings.db_grants.retain(|held| {
                        held.connection != id || !crate::recent::same(&held.project, project)
                    });
                    settings.db_grants.push(grant);
                });
            }
        }
    }
}

/// What an agent asked for.
#[derive(Debug, Clone, PartialEq, Eq)]
enum Op {
    Connections,
    Tables {
        filter: String,
    },
    Describe {
        table: String,
    },
    Show {
        table: String,
    },
    Query {
        sql: String,
        title: String,
        run: bool,
    },
}

/// One call of an authenticated pane, held until it is answered.
#[derive(Clone)]
pub struct Call {
    session: SessionId,
    agent: &'static str,
    folder: String,
    /// The connection as the agent named it.
    wanted: String,
    op: Op,
    records: Vec<Value>,
    reply: Option<Sender<Reply>>,
}

/// Never shows the saved connections it holds.
impl std::fmt::Debug for Call {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        write!(f, "Call({}, {:?})", self.session.0, self.op)
    }
}

/// A saved connection, without its secrets. `hidden` is what must be cut out of anything said about it.
#[derive(Clone, PartialEq, Eq)]
pub struct Connection {
    id: String,
    name: String,
    engine: String,
    read_only: bool,
    hidden: Vec<String>,
}

/// Never shows where the connection is.
impl std::fmt::Debug for Connection {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        write!(f, "Connection({:?}, {})", self.name, self.engine)
    }
}

impl Connection {
    fn of(record: &Value) -> Self {
        let text = |key: &str| record[key].as_str().unwrap_or_default().to_owned();
        Self {
            id: text("id"),
            name: text("name"),
            engine: text("engine"),
            read_only: record["readOnly"].as_bool().unwrap_or(false),
            hidden: ["host", "user", "file", "address", "connectionString"]
                .iter()
                .map(|key| text(key))
                .filter(|value| !value.trim_matches([':', '0']).is_empty())
                .collect(),
        }
    }
}

/// What the window holds for database agents.
#[derive(Debug, Default)]
pub struct DbAgents {
    granted: HashSet<(SessionId, String)>,
    /// What each session was refused, with the connection's name.
    denied: HashMap<(SessionId, String), String>,
    /// The question whose card has the keyboard.
    pub keys: Option<u64>,
    asks: Vec<Ask>,
    watches: Vec<Watch>,
    front: Option<(u64, Instant)>,
    next: u64,
    typed: Option<Instant>,
    /// Counts what changed on screen without the person, for the repaint check.
    pub revision: u64,
}

impl DbAgents {
    fn number(&mut self) -> u64 {
        self.next = self.next.wrapping_add(1);
        self.next
    }

    /// Notes that the person is typing in the pane.
    pub(super) fn person_typed(&mut self) {
        self.typed = Some(Instant::now());
    }
}

/// Answers to the agents' questions, and the work done for them off the window's thread.
#[derive(Clone)]
pub enum AgentMsg {
    Listed(Box<Call>, Result<Vec<Value>, String>),
    Read(SessionId, Sender<Reply>, Result<Value, String>),
    Found(Box<Call>, Box<Connection>, Result<read::Found, String>),
    Allow(u64),
    Always(u64),
    Deny(u64),
    /// Runs a query that waits.
    Run(u64),
    /// Takes a waiting query out of the pane.
    Remove(u64),
    /// Brings a waiting query to the front.
    Show(u64),
    /// Gives a question's card the keyboard, or takes it back.
    Keyboard(u64, bool),
}

/// Never shows the records or rows a message carries.
impl std::fmt::Debug for AgentMsg {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.write_str(match self {
            Self::Listed(..) => "Listed",
            Self::Read(..) => "Read",
            Self::Found(..) => "Found",
            Self::Allow(_) => "Allow",
            Self::Always(_) => "Always",
            Self::Deny(_) => "Deny",
            Self::Run(_) => "Run",
            Self::Remove(_) => "Remove",
            Self::Show(_) => "Show",
            Self::Keyboard(..) => "Keyboard",
        })
    }
}

pub(super) fn message(message: AgentMsg) -> Msg {
    Msg::Databases(super::DbMsg::Agent(Box::new(message)))
}

fn reply_to_agent(app: &App, reply: Option<Sender<Reply>>, result: Result<Value, String>) {
    if let Some(reply) = reply {
        reply_to(app, &reply, result);
    }
}

fn alive(app: &App, session: SessionId) -> bool {
    app.panes
        .iter()
        .any(|pane| pane.snapshot.session == session && !pane.ended())
}

/// The tool a call needs, by its place in the list.
fn tool(op: &Op) -> usize {
    match op {
        Op::Connections => 0,
        Op::Tables { .. } => 1,
        Op::Describe { .. } => 2,
        Op::Show { .. } => 3,
        Op::Query { run: false, .. } => 4,
        Op::Query { run: true, .. } => 5,
    }
}

fn parse(words: &[&str]) -> Option<(String, Op)> {
    let text = str::to_string;
    Some(match words {
        ["connections"] => (String::new(), Op::Connections),
        ["tables", of, filter] => (
            text(of),
            Op::Tables {
                filter: text(filter),
            },
        ),
        ["describe", of, table] => (text(of), Op::Describe { table: text(table) }),
        ["show", of, table] => (text(of), Op::Show { table: text(table) }),
        // A pane can send these words without the MCP server's checks.
        [kind @ ("write" | "run"), of, sql, title] if sql.chars().count() <= SQL_MAX => (
            text(of),
            Op::Query {
                sql: text(sql),
                title: title
                    .chars()
                    .filter(|c| !c.is_control())
                    .take(TITLE_MAX)
                    .collect(),
                run: *kind == "run",
            },
        ),
        _ => return None,
    })
}

/// Answers one `db` request of an authenticated agent pane.
pub(crate) fn request(
    app: &mut App,
    words: &[&str],
    session: SessionId,
    folder: &str,
    agent: &str,
    reply: Sender<Reply>,
) -> Task<Msg> {
    let access = app.settings.session_tools;
    if words == ["brief"] {
        let result = if access.db_tool(0) {
            Ok(brief(app, folder))
        } else {
            Err(OFF.to_owned())
        };
        reply_to_agent(app, Some(reply), result);
        return Task::none();
    }
    if words == ["result"] {
        let result = if access.db_tool(TOOLS.len() - 1) {
            Ok(place::result(app, session, folder))
        } else {
            Err(OFF.to_string())
        };
        reply_to_agent(app, Some(reply), result);
        return Task::none();
    }
    let Some((wanted, op)) = parse(words) else {
        reply_to_agent(app, Some(reply), Err(HOW.into()));
        return Task::none();
    };
    if !access.db_tool(tool(&op)) {
        reply_to_agent(app, Some(reply), Err(OFF.into()));
        return Task::none();
    }
    let call = Box::new(Call {
        session,
        agent: crate::app::notebook_agents::author(agent),
        folder: folder.to_string(),
        wanted,
        op,
        records: Vec::new(),
        reply: Some(reply),
    });
    crate::work::perform(async { read::connections().await }, move |records| {
        message(AgentMsg::Listed(call.clone(), records))
    })
}

fn find(records: &[Value], wanted: &str) -> Option<Connection> {
    let text = |record: &Value, key: &str| record[key].as_str().unwrap_or_default().to_lowercase();
    let wanted = wanted.to_lowercase();
    records
        .iter()
        .filter(|record| record["agents"].as_str() != Some("off"))
        .find(|record| text(record, "id") == wanted)
        .or_else(|| {
            let mut named = records
                .iter()
                .filter(|r| r["agents"].as_str() != Some("off"))
                .filter(|r| text(r, "name") == wanted);
            named.next().filter(|_| named.next().is_none())
        })
        .map(Connection::of)
}

/// Builds the names and access states shared at database session start.
fn brief(app: &App, folder: &str) -> Value {
    const INTRO: &str = "Dawsha holds the person's saved databases. Use these tools, not a shell client or a connection string.";
    let mut always = Vec::new();
    let mut asked = Vec::new();
    for record in app
        .db
        .connections
        .iter()
        .filter(|record| record["agents"].as_str() != Some("off"))
        .take(12)
    {
        let Some((id, item)) = brief_item(record) else {
            continue;
        };
        if app
            .settings
            .db_grants
            .iter()
            .any(|grant| grant.connection == id && crate::recent::same(&grant.project, folder))
        {
            always.push(item);
        } else {
            asked.push(item);
        }
    }
    let mut lines = vec![INTRO.to_owned()];
    if !always.is_empty() {
        lines.push(format!(
            "Read without asking in this folder: {}.",
            always.join(", ")
        ));
    }
    if !asked.is_empty() {
        lines.push(format!("Asked at first use: {}.", asked.join(", ")));
    }
    lines.push("Call db_connections for the current list.".into());
    serde_json::json!({"instructions": lines.join(" ")})
}

fn brief_item(record: &Value) -> Option<(&str, String)> {
    let name: String = record["name"]
        .as_str()?
        .chars()
        .filter(|ch| !ch.is_control())
        .take(44)
        .collect();
    if name.is_empty() {
        return None;
    }
    let engine = record["engine"]
        .as_str()
        .filter(|engine| {
            matches!(
                *engine,
                "postgres" | "mysql" | "sqlserver" | "sqlite" | "mongodb" | "redis"
            )
        })
        .unwrap_or("database");
    Some((
        record["id"].as_str().unwrap_or_default(),
        format!("{name} ({engine})"),
    ))
}

fn listed(app: &mut App, mut call: Box<Call>, records: Result<Vec<Value>, String>) -> Task<Msg> {
    let records = records.map_err(|_| "The saved connections could not be read.".to_string());
    let refused = if !alive(app, call.session) {
        Some(GONE)
    } else if !app.settings.session_tools.db_tool(tool(&call.op)) {
        Some(OFF)
    } else {
        None
    };
    let records = match (refused, records) {
        (None, Ok(records)) => records,
        (Some(why), _) => {
            reply_to_agent(app, call.reply.take(), Err(why.into()));
            return Task::none();
        }
        (None, Err(why)) => {
            reply_to_agent(app, call.reply.take(), Err(why));
            return Task::none();
        }
    };
    call.records = records
        .into_iter()
        .filter(|record| record["agents"].as_str() != Some("off"))
        .collect();
    if call.op == Op::Connections {
        let result = place::connections(app, &call);
        reply_to_agent(app, call.reply.take(), Ok(result));
        return Task::none();
    }
    let Some(connection) = find(&call.records, &call.wanted) else {
        reply_to_agent(app, call.reply.take(), Err(NO_CONNECTION.into()));
        return Task::none();
    };
    if connection.engine == "mongodb" && matches!(call.op, Op::Query { .. }) {
        reply_to_agent(app, call.reply.take(), Err(NO_SQL.into()));
        return Task::none();
    }
    if app
        .db
        .agents
        .denied
        .contains_key(&(call.session, connection.id.clone()))
    {
        reply_to_agent(app, call.reply.take(), Err(DENIED.into()));
        return Task::none();
    }
    if ask::allowed(app, call.session, &call.folder, &connection.id) {
        proceed(app, call, connection)
    } else {
        ask::ask(app, call, connection)
    }
}

/// Does what a call asked for on a connection its session may use.
fn proceed(app: &mut App, mut call: Box<Call>, connection: Connection) -> Task<Msg> {
    // The switch may have been turned off while the person was asked.
    if !app.settings.session_tools.db_tool(tool(&call.op)) {
        reply_to_agent(app, call.reply.take(), Err(OFF.into()));
        return Task::none();
    }
    app.db.agents.revision += 1;
    match call.op.clone() {
        Op::Connections => Task::none(),
        Op::Tables { .. } | Op::Describe { .. } => {
            let Some(reply) = call.reply.take() else {
                return Task::none();
            };
            let from = read::From::new(app, &call, &connection);
            let (op, session) = (call.op.clone(), call.session);
            crate::work::perform(read::describe(from, op), move |result| {
                message(AgentMsg::Read(session, reply.clone(), result))
            })
        }
        Op::Show { table } => {
            let from = read::From::new(app, &call, &connection);
            crate::work::perform(read::find(from, table), move |found| {
                message(AgentMsg::Found(
                    call.clone(),
                    Box::new(connection.clone()),
                    found,
                ))
            })
        }
        Op::Query { sql, title, run } => place::query(app, call, connection, &sql, &title, run),
    }
}

pub(super) fn update(app: &mut App, message: AgentMsg) -> Task<Msg> {
    match message {
        AgentMsg::Listed(call, records) => listed(app, call, records),
        AgentMsg::Read(session, reply, result) => {
            let result = if alive(app, session) {
                result
            } else {
                Err(GONE.into())
            };
            reply_to_agent(app, Some(reply), result);
            Task::none()
        }
        AgentMsg::Found(mut call, connection, found) => match found {
            Ok(found) if alive(app, call.session) => place::table(app, call, *connection, found),
            found => {
                let why = found.err().unwrap_or_else(|| GONE.into());
                reply_to_agent(app, call.reply.take(), Err(why));
                Task::none()
            }
        },
        AgentMsg::Allow(id) => ask::allow(app, id, false),
        AgentMsg::Always(id) => ask::allow(app, id, true),
        AgentMsg::Deny(id) => ask::deny(app, id),
        AgentMsg::Run(id) => place::run(app, id),
        AgentMsg::Remove(id) => place::remove(app, id),
        AgentMsg::Show(id) => place::show(app, id),
        AgentMsg::Keyboard(id, on) => {
            if on {
                app.db.agents.keys = Some(id);
            } else if app.db.agents.keys == Some(id) {
                app.db.agents.keys = None;
            }
            Task::none()
        }
    }
}

/// Ends waits that took too long, forgets queries the person closed, and calls for the person.
pub(crate) fn tick(app: &mut App) -> Task<Msg> {
    place::tick(app);
    ask::tick(app)
}

/// A pane ended: its questions and grants are dropped and what it runs is stopped.
pub(crate) fn pane_gone(app: &mut App, session: SessionId) {
    ask::pane_gone(app, session);
    place::pane_gone(app, session);
    app.db.agents.granted.retain(|(of, _)| *of != session);
    app.db.agents.denied.retain(|(of, _), _| *of != session);
    app.db.agents.revision += 1;
}

/// Every session is gone with the supervisor: what each was allowed goes with it.
pub(crate) fn forget_sessions(app: &mut App) {
    let sessions: Vec<SessionId> = app.panes.iter().map(|p| p.snapshot.session).collect();
    for session in sessions {
        pane_gone(app, session);
    }
}

/// Marks the sessions whose agent waits for the person.
pub(crate) fn mark_waiting(app: &mut App) {
    let waiting: Vec<SessionId> = ask::sessions(&app.db.agents)
        .chain(place::sessions(&app.db.agents))
        .collect();
    for pane in &mut app.panes {
        if pane.exit.is_none() && waiting.contains(&pane.snapshot.session) {
            pane.activity = Some(dawsha_status::rules::RuleState::Blocked);
        }
    }
}
