//! Agents and the HTTP workspace: `dawsha http` requests from panes, the approvals the person answers, and giving new
//! agent panes the `dawsha-http` tools.

#[path = "http_agents_host.rs"]
mod host;

pub(super) use host::same_folder;

pub use host::{Facts, Hub, Pending, WindowHost};

use crate::app::{App, Msg};
use crate::mcp_attach::{self, McpEntry};
use crate::pane::Kind;
use dawsha_cli::{Reply, Request};
use dawsha_core::ids::SessionId;
use dawsha_http::agent::{AgentAccess, HttpAgentBridge};
use iced::keyboard::{self, key::Named};
use iced::Task;
use serde_json::Value;
use std::sync::mpsc::Sender;
use std::sync::Arc;
use std::time::{Duration, Instant};

/// Allow is ignored this long after a request comes to the front, so a click meant for another cannot approve it.
pub const ARM_AFTER: Duration = Duration::from_millis(500);

/// What the window holds for agent requests.
#[derive(Default)]
pub struct HttpAgents {
    pub hub: Arc<Hub>,
    bridge: Option<Arc<HttpAgentBridge<WindowHost>>>,
    /// The server new agent panes are started with, once its config file is written.
    pub entry: Option<McpEntry>,
    /// The request at the front and since when.
    front: Option<(u64, Instant)>,
    /// The request whose "Always on" box is ticked.
    pub remember: Option<u64>,
    /// The request whose card has the keyboard: Enter allows it and Escape denies it.
    pub keys: Option<u64>,
}

/// What happens to agent requests in the window.
#[derive(Debug, Clone)]
pub enum HttpAgentMsg {
    Allow(u64),
    Deny(u64),
    /// Denies the request and opens it for the person to change and send themselves.
    EditFirst(u64),
    /// Ticks "Always on <environment>" for this request.
    Remember(u64, bool),
    /// The card was pressed, or something else was.
    Keyboard(u64, bool),
    Ready(Result<McpEntry, String>),
}

impl HttpAgents {
    /// The extra start arguments for an agent pane while access is on.
    pub fn start_args(&self, access: AgentAccess, kind: Kind) -> Vec<String> {
        match &self.entry {
            Some(entry) if access != AgentAccess::Off => mcp_attach::http_args(entry, kind),
            _ => Vec::new(),
        }
    }
}

/// Writes the MCP server entry for agent panes.
pub fn prepare() -> Task<Msg> {
    crate::work::perform(
        async {
            let program = std::env::current_exe()
                .map_err(|error| format!("Could not find Dawsha's own folder: {error}"))?
                .with_file_name(if cfg!(windows) {
                    "dawsha.exe"
                } else {
                    "dawsha"
                });
            mcp_attach::prepare_http(&dawsha_supervisor::paths::data_dir(), program)
        },
        |result| Msg::HttpAgents(HttpAgentMsg::Ready(result)),
    )
}

/// Copies what requests read from the window. Turning access off denies what waits and stops what runs.
pub(crate) fn sync(app: &App) {
    let hub = &app.http_agents.hub;
    let off = app.settings.http.access == AgentAccess::Off;
    {
        let mut facts = hub.facts();
        facts.settings = app.settings.http.clone();
        facts.window_folder = app.http.owner.clone();
        facts.window_environment = app
            .http
            .workspace
            .as_ref()
            .and_then(|w| w["activeEnvironmentId"].as_str())
            .map(str::to_owned);
    }
    if off {
        hub.close_all();
    }
}

/// `dawsha http ...`: answered off the window's thread by the bridge, which checks the pane itself.
pub(crate) fn request(app: &mut App, request: Request, reply: Sender<Reply>) -> Task<Msg> {
    sync(app);
    let pane = request.pane.as_ref();
    let lacks = pane.is_some_and(|pane| app.agents.host.lock().panes.lacks_secret(&pane.id));
    if lacks {
        let _ = reply.send(Reply {
            ok: false,
            exit: 1,
            out: crate::pane_secrets::NO_SECRET.to_string(),
        });
        return Task::none();
    }
    let panes = app.agents.host.clone();
    let bridge = app
        .http_agents
        .bridge
        .get_or_insert_with(|| {
            Arc::new(HttpAgentBridge::new(WindowHost {
                hub: app.http_agents.hub.clone(),
                panes: panes.clone(),
            }))
        })
        .clone();
    std::thread::spawn(move || {
        let (id, token) = request
            .pane
            .as_ref()
            .map_or(("", ""), |pane| (pane.id.as_str(), pane.token.as_str()));
        let answer = bridge.handle(&request.args, id, token);
        let out = panes.lock().panes.redact(&answer.out);
        let _ = reply.send(Reply {
            ok: answer.ok,
            exit: i32::from(!answer.ok),
            out,
        });
    });
    Task::none()
}

/// A pane ended: what it waits for is denied and what it runs is stopped.
pub(crate) fn pane_gone(app: &mut App, session: SessionId) {
    let id = session.0.to_string();
    app.http_agents.hub.close_pane(&id);
    if let Some(bridge) = &app.http_agents.bridge {
        bridge.forget_pane(&id);
    }
}

/// Keeps the window and the request threads in step; runs on every tick.
pub(crate) fn tick(app: &mut App) -> Task<Msg> {
    sync(app);
    let owner = app.http.owner.clone();
    let side = &app.http.side;
    if side.workspace.is_some() {
        let folder = side.folder.clone().flatten();
        let seen = app.http_agents.hub.seen_history(folder.as_deref());
        for entry in seen {
            if !app
                .http
                .side
                .history
                .iter()
                .any(|old| old["id"] == entry["id"])
            {
                app.http.side.history.insert(0, entry);
            }
        }
        if let Some(jar) = app.http_agents.hub.seen_cookies(folder.as_deref()) {
            app.http.side.cookies = jar;
        }
    }
    let mut added = false;
    for entry in app.http_agents.hub.take_history(owner.as_deref()) {
        if !app
            .http
            .history
            .iter()
            .any(|old: &Value| old["id"] == entry["id"])
        {
            app.http.history.insert(0, entry);
            added = true;
        }
    }
    if added {
        crate::app::http_view_data::refresh(&mut app.http);
    }
    if let Some(jar) = app.http_agents.hub.take_cookies(owner.as_deref()) {
        app.http.cookies = jar;
    }
    if app.http.page == crate::app::http::HttpPage::Mocks {
        crate::app::http::mocks::refresh(app);
    }
    let front = app.http_agents.hub.front().map(|(pending, _)| pending.id);
    if front == app.http_agents.front.map(|(id, _)| id) {
        return Task::none();
    }
    app.http_agents.front = front.map(|id| (id, Instant::now()));
    match (front, app.main_window) {
        (Some(_), Some(window)) => iced::window::request_user_attention(
            window,
            Some(iced::window::UserAttention::Informational),
        ),
        _ => Task::none(),
    }
}

/// Handles the approval prompt's buttons.
pub(crate) fn update(app: &mut App, message: HttpAgentMsg) -> Task<Msg> {
    match message {
        HttpAgentMsg::Allow(id) => allow(app, id),
        HttpAgentMsg::Deny(id) => {
            app.http_agents.hub.answer(id, false);
        }
        HttpAgentMsg::EditFirst(id) => {
            let edit = edit_first(app, id);
            return Task::batch([edit, tick(app)]);
        }
        HttpAgentMsg::Remember(id, on) => app.http_agents.remember = on.then_some(id),
        HttpAgentMsg::Keyboard(id, true) => app.http_agents.keys = Some(id),
        HttpAgentMsg::Keyboard(id, false) => {
            if app.http_agents.keys == Some(id) {
                app.http_agents.keys = None;
            }
        }
        HttpAgentMsg::Ready(result) => {
            app.restore.http_settled = true;
            match result {
                Ok(entry) => app.http_agents.entry = Some(entry),
                Err(why) => app.status = why,
            }
        }
    }
    tick(app)
}

/// The agent's own request never goes out once the person takes it over.
fn edit_first(app: &mut App, id: u64) -> Task<Msg> {
    let Some(pending) = app
        .http_agents
        .hub
        .waiting()
        .into_iter()
        .find(|pending| pending.id == id)
    else {
        return Task::none();
    };
    if app.http.workspace.is_none() {
        app.status = "The HTTP workspace is still loading.".to_owned();
        return Task::none();
    }
    if !app.http_agents.hub.answer(id, false) {
        return Task::none();
    }
    crate::app::http::edit_agent_request(app, &pending.approval)
}

/// Allows the request at the front, and remembers its environment when the box is ticked, as Dawsha 1's "always-env".
fn allow(app: &mut App, id: u64) {
    let armed = app
        .http_agents
        .front
        .is_some_and(|(front, since)| front == id && since.elapsed() >= ARM_AFTER);
    let Some((pending, _)) = app.http_agents.hub.front() else {
        return;
    };
    if !armed || pending.id != id || app.settings.http.access == AgentAccess::Off {
        return;
    }
    if app.http_agents.remember == Some(id) {
        if let Some(environment) = pending.approval.environment_id.clone() {
            crate::app::prefs::change_settings(app, |settings| {
                if !settings.http.trusted.contains(&environment) {
                    settings.http.trusted.push(environment);
                }
            });
        }
    }
    app.http_agents.remember = None;
    app.http_agents.hub.answer(id, true);
}

/// Enter and Escape for the card that has the keyboard. Any other key gives the keyboard back, so typing that follows
/// a press on the card never answers it.
pub(crate) fn key(app: &mut App, event: &keyboard::Event) -> Option<Task<Msg>> {
    let id = app.http_agents.keys?;
    let keyboard::Event::KeyPressed {
        key,
        modifiers,
        repeat,
        ..
    } = event
    else {
        return None;
    };
    if matches!(
        key,
        keyboard::Key::Named(Named::Shift | Named::Control | Named::Alt | Named::Super)
    ) {
        return None;
    }
    let front = app.http_agents.hub.front().map(|(pending, _)| pending.id);
    let elsewhere = app.dialog_open()
        || app.show_settings
        || app.show_new
        || app.show_folders
        || app.show_resume
        || app.http.menu.is_some()
        || app.keyboard.wants_all_keys();
    let answer = match key {
        keyboard::Key::Named(Named::Enter) => HttpAgentMsg::Allow(id),
        keyboard::Key::Named(Named::Escape) => HttpAgentMsg::Deny(id),
        _ => {
            app.http_agents.keys = None;
            return None;
        }
    };
    if front != Some(id) || elsewhere || !modifiers.is_empty() {
        app.http_agents.keys = None;
        return None;
    }
    if *repeat {
        return Some(Task::none());
    }
    Some(update(app, answer))
}
