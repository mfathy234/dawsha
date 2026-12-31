//! The connection dialog and local discovery.

use super::run::send;
use super::{DbMsg, DbOp};
use crate::app::{App, Msg};
use iced::Task;

/// The values typed in the connection dialog.
#[derive(Clone, PartialEq, Debug)]
pub struct ConnectionForm {
    /// Id of the connection being edited, empty for a new one.
    pub id: String,
    /// Name.
    pub name: String,
    /// Engine selection.
    pub engine: String,
    /// Host.
    pub host: String,
    /// Port.
    pub port: String,
    /// Whether the person has changed the engine's default port.
    pub port_user_changed: bool,
    /// Database.
    pub database: String,
    /// SQLite file.
    pub file: String,
    /// Username.
    pub user: String,
    /// Password; only sealed by the connection store.
    pub password: String,
    /// Connection string.
    pub connection_string: String,
    /// Whether the connection string is edited instead of the details.
    pub connection_string_mode: bool,
    /// Use TLS.
    pub ssl: bool,
    /// Refuse all writes.
    pub read_only: bool,
    /// Use the Windows account on SQL Server.
    pub auth_windows: bool,
    /// What database agents may do with this connection.
    pub agents: AgentsChoice,
    /// Whether the person picked that choice in this dialog.
    pub agents_picked: bool,
    /// The folder an allowed choice belongs to.
    pub agents_project: Option<String>,
    /// Other folder grants to remove when this form is saved.
    pub agents_forget: Vec<String>,
    /// Grants for other folders shown as removable chips.
    pub agents_others: Vec<String>,
}

/// Agent access for a saved connection.
#[derive(Clone, Copy, PartialEq, Eq, Debug, Default)]
pub enum AgentsChoice {
    Off,
    #[default]
    Ask,
    Project,
}

impl AgentsChoice {
    pub fn record(self) -> &'static str {
        match self {
            Self::Off => "off",
            Self::Ask | Self::Project => "ask",
        }
    }

    pub fn is_off(self) -> bool {
        self == Self::Off
    }

    pub fn is_ask(self) -> bool {
        self == Self::Ask
    }

    pub fn is_project(self) -> bool {
        self == Self::Project
    }
}

impl Default for ConnectionForm {
    fn default() -> Self {
        Self {
            id: String::new(),
            name: String::new(),
            engine: "postgres".into(),
            host: "localhost".into(),
            port: "5432".into(),
            port_user_changed: false,
            database: String::new(),
            file: String::new(),
            user: String::new(),
            password: String::new(),
            connection_string: String::new(),
            connection_string_mode: false,
            ssl: false,
            read_only: true,
            auth_windows: false,
            agents: AgentsChoice::Ask,
            agents_picked: false,
            agents_project: None,
            agents_forget: Vec::new(),
            agents_others: Vec::new(),
        }
    }
}

fn default_port(engine: &str) -> &'static str {
    match engine {
        "postgres" => "5432",
        "mysql" => "3306",
        "sqlserver" => "1433",
        "mongodb" => "27017",
        "redis" => "6379",
        _ => "",
    }
}

/// Loads the form's agent access from a saved connection and current grants.
pub(super) fn fill_agents(app: &mut App, record: &serde_json::Value) {
    let id = record["id"].as_str().unwrap_or_default().to_owned();
    let project = focused_project(app);
    let grants: Vec<_> = app
        .settings
        .db_grants
        .iter()
        .filter(|grant| grant.connection == id)
        .cloned()
        .collect();
    let allowed_here = project.as_ref().is_some_and(|folder| {
        grants
            .iter()
            .any(|grant| crate::recent::same(&grant.project, folder))
    });
    let form = &mut app.db.form;
    form.agents = if record["agents"].as_str() == Some("off") {
        AgentsChoice::Off
    } else if allowed_here {
        AgentsChoice::Project
    } else {
        AgentsChoice::Ask
    };
    form.agents_project = project;
    form.agents_others = grants
        .into_iter()
        .filter(|grant| {
            !form
                .agents_project
                .as_ref()
                .is_some_and(|folder| crate::recent::same(&grant.project, folder))
        })
        .map(|grant| grant.project)
        .collect();
    form.agents_forget.clear();
    form.agents_picked = false;
}

fn focused_project(app: &App) -> Option<String> {
    app.panes
        .get(app.focused)
        .filter(|pane| pane.kind.agent().is_some() && !pane.ended())
        .and_then(|pane| crate::app::notebook_links::pane_folder(app, pane.snapshot.session))
        .or_else(|| app.settings.folder.clone())
}

pub(super) fn form(app: &mut App, message: DbMsg) -> Task<Msg> {
    if matches!(&message, DbMsg::OpenForm) {
        app.db.menu = None;
        app.db.form = super::ConnectionForm::default();
        fill_agents(app, &serde_json::Value::Null);
        app.db.connection_dialog_open = true;
        app.db.editing_connection = false;
        app.db.busy = false;
        app.db.form_request = app.db.next_request();
        app.db.status.clear();
        return Task::none();
    }
    if let DbMsg::EditConnection(id) = &message {
        let id = id.clone();
        app.db.menu = None;
        app.db.form = super::ConnectionForm {
            id: id.clone(),
            ..super::ConnectionForm::default()
        };
        fill_agents(app, &serde_json::Value::Null);
        app.db.connection_dialog_open = true;
        app.db.editing_connection = true;
        app.db.status.clear();
        // Temporarily selects the dialog's connection for the worker.
        let shown = std::mem::replace(&mut app.db.selected, id);
        let task = send(app, DbOp::Edit, None);
        app.db.selected = shown;
        return task;
    }
    let state = &mut app.db;
    match message {
        DbMsg::OpenForm | DbMsg::EditConnection(_) => return Task::none(),
        DbMsg::CloseForm => {
            state.connection_dialog_open = false;
            state.busy = false;
            state.form_request = state.next_request();
            state.status.clear();
        }
        DbMsg::Field(field, value) => {
            let form = &mut state.form;
            match field {
                "name" => form.name = value,
                "engine" => {
                    if !form.port_user_changed {
                        form.port = default_port(&value).into();
                    }
                    form.engine = value;
                }
                "host" => form.host = value,
                "port" => {
                    form.port = value;
                    form.port_user_changed = true;
                }
                "database" => form.database = value,
                "file" => form.file = value,
                "user" => form.user = value,
                "password" => form.password = value,
                "connection_string" => form.connection_string = value,
                "agents" => {
                    form.agents_picked = true;
                    form.agents = match value.as_str() {
                        "off" => AgentsChoice::Off,
                        "project" => AgentsChoice::Project,
                        _ => AgentsChoice::Ask,
                    }
                }
                "agents_forget" => {
                    if let Some(at) = form
                        .agents_others
                        .iter()
                        .position(|folder| folder == &value)
                    {
                        form.agents_forget.push(form.agents_others.remove(at));
                    }
                }
                _ => {}
            }
        }
        DbMsg::Toggle(field, value) => match field {
            "ssl" => state.form.ssl = value,
            "read_only" => state.form.read_only = value,
            "auth_windows" => state.form.auth_windows = value,
            _ => {}
        },
        DbMsg::ConnectionMode(enabled) => {
            state.form.connection_string_mode = enabled;
            state.status.clear();
        }
        DbMsg::BrowseFile => return browse(app),
        DbMsg::FilePicked(Some(path)) if state.connection_dialog_open => state.form.file = path,
        DbMsg::Test | DbMsg::Save => {
            if state.busy {
                return Task::none();
            }
            state.status.clear();
            let form = Box::new(state.form.clone());
            let op = if matches!(message, DbMsg::Test) {
                DbOp::Test(form)
            } else {
                DbOp::Save(form)
            };
            return send(app, op, None);
        }
        DbMsg::Discover => {
            state.menu = None;
            return send(app, DbOp::Discover, None);
        }
        DbMsg::CloseDiscovery => state.discovery_open = false,
        DbMsg::PickCandidate(index) => pick_candidate(app, index),
        _ => {}
    }
    Task::none()
}

fn pick_candidate(app: &mut App, index: usize) {
    let Some(candidate) = app.db.candidates.get(index).cloned() else {
        return;
    };
    let engine = match candidate.engine {
        dawsha_db::types::Engine::SqlServer => "sqlserver",
        dawsha_db::types::Engine::Postgres => "postgres",
        dawsha_db::types::Engine::Mysql => "mysql",
        dawsha_db::types::Engine::MongoDb => "mongodb",
        dawsha_db::types::Engine::Sqlite => "sqlite",
        dawsha_db::types::Engine::Redis => "redis",
    };
    app.db.form = super::ConnectionForm {
        engine: engine.into(),
        name: candidate.name,
        host: candidate.host,
        port: candidate.port.to_string(),
        port_user_changed: true,
        file: candidate
            .file
            .map_or_else(String::new, |path| path.to_string_lossy().into_owned()),
        ..super::ConnectionForm::default()
    };
    fill_agents(app, &serde_json::Value::Null);
    app.db.discovery_open = false;
    app.db.connection_dialog_open = true;
    app.db.editing_connection = false;
    app.db.status = "Candidate details filled in. Test and save to connect.".into();
}

fn browse(app: &App) -> Task<Msg> {
    let root = app.settings.folder.clone();
    crate::work::perform(
        async move {
            let dialog = rfd::AsyncFileDialog::new()
                .set_title("Choose a SQLite database")
                .add_filter("SQLite database", &["db", "sqlite", "sqlite3"]);
            let dialog = match root {
                Some(path) => dialog.set_directory(path),
                None => dialog,
            };
            dialog
                .pick_file()
                .await
                .map(|file| file.path().display().to_string())
        },
        |path| Msg::Databases(DbMsg::FilePicked(path)),
    )
}
