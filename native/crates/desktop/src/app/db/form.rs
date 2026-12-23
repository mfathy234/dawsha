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
        }
    }
}

fn default_port(engine: &str) -> &'static str {
    match engine {
        "postgres" => "5432",
        "mysql" => "3306",
        "sqlserver" => "1433",
        "mongodb" => "27017",
        _ => "",
    }
}

pub(super) fn form(app: &mut App, message: DbMsg) -> Task<Msg> {
    let state = &mut app.db;
    match message {
        DbMsg::OpenForm => {
            state.menu = None;
            state.form = super::ConnectionForm::default();
            state.connection_dialog_open = true;
            state.editing_connection = false;
            state.busy = false;
            state.form_request = state.next_request();
            state.status.clear();
        }
        DbMsg::EditConnection(id) => {
            state.menu = None;
            state.form = super::ConnectionForm {
                id: id.clone(),
                ..super::ConnectionForm::default()
            };
            state.connection_dialog_open = true;
            state.editing_connection = true;
            state.status.clear();
            // The dialog's connection, which need not be the one on screen.
            let shown = std::mem::replace(&mut app.db.selected, id);
            let task = send(app, DbOp::Edit, None);
            app.db.selected = shown;
            return task;
        }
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
