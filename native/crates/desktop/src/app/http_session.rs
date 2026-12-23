//! The project of the session the Side panel shows: its variables, secrets, trust, cookies and calls, kept apart from
//! the project the HTTP screen is on.

use super::agents::same_folder;
use super::http_persistence::machine_state_lock;
use super::quick::QuickMsg;
use super::{HttpMsg, HttpState};
use crate::app::{App, Layout, Msg};
use dawsha_core::ids::SessionId;
use iced::Task;
use serde_json::Value;
use std::path::{Path, PathBuf};

/// What was read of a session's project while the HTTP screen is on another one.
#[derive(Default)]
pub struct SideProject {
    /// The project of the session shown; `Some(None)` is the personal workspace.
    pub folder: Option<Option<String>>,
    pub workspace: Option<Value>,
    pub cookies: Vec<Value>,
    pub history: Vec<Value>,
    pub error: Option<String>,
    loading: bool,
    seq: u64,
}

/// A read of one project. Its values are never printed.
#[derive(Clone)]
pub struct Loaded {
    seq: u64,
    read: Result<(Value, Vec<Value>, Vec<Value>), String>,
}

impl Loaded {
    pub fn new(seq: u64, read: Result<(Value, Vec<Value>, Vec<Value>), String>) -> Self {
        Self { seq, read }
    }
}

impl std::fmt::Debug for Loaded {
    fn fmt(&self, formatter: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        formatter.write_str("Loaded")
    }
}

/// The project a session works in, written as the HTTP screen writes it when they are the same folder.
pub fn folder_of(app: &App, session: SessionId) -> Option<String> {
    let pane = app
        .panes
        .iter()
        .find(|pane| pane.snapshot.session == session)?;
    let folder = pane
        .launch
        .as_ref()
        .map(|launch| launch.cwd.as_str())
        .filter(|cwd| !cwd.is_empty())
        .or(pane.folder.as_deref())?;
    match app.http.owner.as_deref() {
        Some(owner) if Path::new(owner) == Path::new(folder) || same_folder(owner, folder) => {
            Some(owner.to_owned())
        }
        _ => Some(folder.to_owned()),
    }
}

/// Whether the HTTP screen already holds this project.
pub fn on_screen(state: &HttpState, folder: &Option<String>) -> bool {
    state.workspace.is_some() && state.owner == *folder
}

pub fn workspace<'a>(state: &'a HttpState, folder: &Option<String>) -> Option<&'a Value> {
    if on_screen(state, folder) {
        state.workspace.as_ref()
    } else if state.side.folder.as_ref() == Some(folder) {
        state.side.workspace.as_ref()
    } else {
        None
    }
}

pub fn error<'a>(state: &'a HttpState, folder: &Option<String>) -> Option<&'a str> {
    if state.owner == *folder {
        state.error.as_deref()
    } else {
        state.side.error.as_deref()
    }
}

/// The calls of one session, newest first, from the project on screen and from its own.
pub fn calls<'a>(state: &'a HttpState, pane_id: &str) -> Vec<&'a Value> {
    let mine = |entry: &&Value| {
        entry["paneId"].as_str() == Some(pane_id)
            || entry["caller"]["paneId"].as_str() == Some(pane_id)
    };
    let mut calls: Vec<&Value> = state.history.iter().filter(mine).collect();
    for entry in state.side.history.iter().filter(mine) {
        if !calls.iter().any(|old| old["id"] == entry["id"]) {
            calls.push(entry);
        }
    }
    calls.sort_by_key(|entry| std::cmp::Reverse(entry["at"].as_i64().unwrap_or_default()));
    calls
}

/// The session whose HTTP tab the Side panel shows.
pub(crate) fn shown(app: &App) -> Option<SessionId> {
    let panel = app.layout == Layout::Panel
        && app.settings.sessions.panel_open
        && app.settings.sessions.panel_tab == crate::sessions_prefs::SideTab::Http;
    panel
        .then(|| app.panes.get(app.focused))
        .flatten()
        .map(|pane| pane.snapshot.session)
}

/// Follows the focused session into its project; runs after every message.
pub(crate) fn follow(app: &mut App) -> Task<Msg> {
    let Some(session) = shown(app) else {
        return Task::none();
    };
    let folder = folder_of(app, session);
    if app.http.side.folder.as_ref() != Some(&folder) {
        app.http.quick.move_to(&folder);
        app.http.side = SideProject {
            folder: Some(folder.clone()),
            seq: app.http.side.seq,
            ..SideProject::default()
        };
    }
    if on_screen(&app.http, &folder) {
        // What the screen holds is live; a copy kept here would go stale.
        app.http.side.workspace = None;
        app.http.side.history.clear();
        app.http.side.cookies.clear();
        return Task::none();
    }
    let side = &mut app.http.side;
    if side.workspace.is_some() || side.loading || side.error.is_some() {
        return Task::none();
    }
    side.loading = true;
    side.seq = side.seq.wrapping_add(1);
    read(side.seq, folder)
}

fn read(seq: u64, folder: Option<String>) -> Task<Msg> {
    let data = dawsha_supervisor::paths::data_dir();
    crate::work::perform(
        async move {
            std::thread::spawn(move || load(&data, folder.as_deref()))
                .join()
                .unwrap_or_else(|_| Err("The HTTP load worker stopped unexpectedly.".to_owned()))
        },
        move |read| {
            Msg::Http(HttpMsg::Quick(QuickMsg::Loaded(Box::new(Loaded::new(
                seq, read,
            )))))
        },
    )
}

fn load(data: &Path, folder: Option<&str>) -> Result<(Value, Vec<Value>, Vec<Value>), String> {
    // Network and device paths are refused before any file call.
    if folder.is_some_and(|folder| !dawsha_core::local_path::is_local(Path::new(folder))) {
        return Err("The HTTP workspace of a network folder is not read.".to_owned());
    }
    let root = dawsha_http::workspace_root(folder);
    let machine = dawsha_http::machine_file(data, folder);
    let store = crate::secrets::WindowsSecretStore::new(data.join("secrets"));
    let scoped = dawsha_http::WorkspaceSecrets::new(&store, folder);
    let _machine_lock = machine_state_lock()?;
    let mut workspace = dawsha_http::load_workspace_with_secrets(&root, &machine, &store, &scoped)?;
    workspace["projectDir"] = folder.map_or(Value::Null, |folder| Value::String(folder.to_owned()));
    let state = dawsha_http::load_machine_state(&machine, &store)?;
    let rows = |key: &str| state[key].as_array().cloned().unwrap_or_default();
    Ok((workspace, rows("cookies"), rows("history")))
}

pub(super) fn loaded(app: &mut App, answer: Loaded) {
    let side = &mut app.http.side;
    if answer.seq != side.seq {
        return;
    }
    side.loading = false;
    match answer.read {
        Ok((workspace, cookies, history)) => {
            side.workspace = Some(workspace);
            side.cookies = cookies;
            side.history = history;
        }
        Err(error) => side.error = Some(error),
    }
}

/// Chooses the environment of the session's project and keeps the choice on this computer.
pub(super) fn set_environment(
    app: &mut App,
    folder: Option<String>,
    id: Option<String>,
) -> Task<Msg> {
    if on_screen(&app.http, &folder) {
        return super::update(app, HttpMsg::SetEnvironment(id));
    }
    if app.http.side.folder.as_ref() != Some(&folder) {
        return Task::none();
    }
    let Some(workspace) = app.http.side.workspace.as_mut() else {
        return Task::none();
    };
    let chosen = id.map_or(Value::Null, Value::String);
    workspace["activeEnvironmentId"] = chosen.clone();
    let data: PathBuf = dawsha_supervisor::paths::data_dir();
    let asked = folder.clone();
    crate::work::perform(
        async move {
            std::thread::spawn(move || {
                let machine = dawsha_http::machine_file(&data, folder.as_deref());
                let store = crate::secrets::WindowsSecretStore::new(data.join("secrets"));
                let _machine_lock = machine_state_lock()?;
                let mut state = dawsha_http::load_machine_state(&machine, &store)?;
                state["activeEnvironmentId"] = chosen;
                dawsha_http::save_machine_state(&machine, &state, &store)
            })
            .join()
            .unwrap_or_else(|_| Err("The HTTP save worker stopped unexpectedly.".to_owned()))
        },
        move |result| super::for_project(asked.clone(), HttpMsg::HistorySaved(result)),
    )
}
