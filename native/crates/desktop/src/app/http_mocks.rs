//! The mock servers of the shown project: saved in its machine file, run in the registry shared with agents, so
//! they keep serving after another project is chosen.

use super::HttpMsg;
use super::{machine_state_lock, paths, save_workspace};
use crate::app::{App, Msg};
use dawsha_http::{MockHit, MockServer};
use iced::widget::text_editor;
use iced::Task;
use serde_json::{json, Value};

const REPLY_LIMIT: usize = 64 * 1024;
const FIRST_PORT: u16 = 4010;

/// One saved route of a mock's collection.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Route {
    pub request: String,
    pub example: String,
    pub method: String,
    pub path: String,
    pub status: u64,
    pub body: String,
}

impl Route {
    pub fn label(&self) -> String {
        format!("{} {}", self.method, self.path)
    }
}

/// A saved mock server and what its editor holds.
#[derive(Default)]
pub struct Panel {
    pub id: String,
    pub name: String,
    pub collection_id: String,
    pub collection: String,
    pub port: String,
    pub delay: String,
    /// The port it listens on while it runs.
    pub live: Option<u16>,
    pub hits: Vec<MockHit>,
    pub routes: Vec<Route>,
    /// The chosen route, by request and example.
    pub chosen: Option<(String, String)>,
    pub path: String,
    pub body: text_editor::Content,
    /// The route the two fields above were filled from.
    loaded: Option<Route>,
    pub reply: Option<Result<(u64, u128, String), String>>,
}

impl Panel {
    pub fn route(&self) -> Option<&Route> {
        self.routes
            .iter()
            .find(|route| {
                self.chosen
                    .as_ref()
                    .is_some_and(|(r, e)| *r == route.request && *e == route.example)
            })
            .or_else(|| self.routes.first())
    }

    pub fn body_changed(&self) -> bool {
        self.route().is_some_and(|route| {
            let text = self.body.text();
            text.strip_suffix('\n').unwrap_or(&text) != route.body
        })
    }
}

#[derive(Default)]
pub struct Mocks {
    pub panels: Vec<Panel>,
    /// The "New mock server" menu is open.
    pub menu: bool,
    /// The open method or status list: the mock, and whether it is the status list.
    pub list: Option<(String, bool)>,
    /// The mock waiting for its deletion to be confirmed.
    pub delete: Option<String>,
    /// The mock whose chosen route waits for its removal to be confirmed.
    pub remove_route: Option<String>,
}

impl Mocks {
    pub fn panel(&self, id: &str) -> Option<&Panel> {
        self.panels.iter().find(|panel| panel.id == id)
    }

    fn panel_mut(&mut self, id: &str) -> Option<&mut Panel> {
        self.panels.iter_mut().find(|panel| panel.id == id)
    }
}

#[derive(Debug, Clone)]
pub enum MockMsg {
    Menu(bool),
    /// A new mock for this collection.
    New(String),
    Toggle(String),
    Port(String, String),
    Delay(String, String),
    CopyUrl(String),
    UseAsEnvironment(String),
    AskDelete(String),
    ConfirmDelete,
    Select(String, String, String),
    AddRoute(String),
    List(Option<(String, bool)>),
    Method(String, &'static str),
    Status(String, u64),
    Path(String, String),
    SavePath(String),
    Body(String, text_editor::Action),
    SaveBody(String),
    AskRemoveRoute(String),
    ConfirmRemoveRoute,
    Cancel,
    SendTest(String),
    Replied(String, Result<(u64, u128, String), String>),
}

/// Where the registry files this project's mocks.
fn folder(app: &App) -> String {
    app.http.owner.clone().unwrap_or_default()
}

fn path_of(url: &str) -> String {
    let mut rest = url;
    if rest.starts_with("{{") {
        rest = rest.find("}}").map_or(rest, |end| &rest[end + 2..]);
    } else if let Some((_, after)) = rest.split_once("://") {
        rest = after.find(['/', '?', '#']).map_or("", |at| &after[at..]);
    }
    let path = rest.split('?').next().unwrap_or("");
    if path.is_empty() {
        "/".to_owned()
    } else {
        path.to_owned()
    }
}

/// The url with its path replaced: an origin or `{{variable}}` prefix stays, the query goes.
fn with_path(url: &str, path: &str) -> String {
    let prefix = if url.starts_with("{{") {
        url.find("}}").map_or("", |end| &url[..end + 2])
    } else if let Some(scheme) = url.find("://") {
        let after = &url[scheme + 3..];
        &url[..scheme + 3 + after.find(['/', '?', '#']).unwrap_or(after.len())]
    } else {
        ""
    };
    format!("{prefix}/{}", path.trim().trim_start_matches('/'))
}

fn routes_of(collection: &Value) -> Vec<Route> {
    let mut routes = Vec::new();
    for (id, request) in collection["requests"].as_object().into_iter().flatten() {
        for example in request["examples"].as_array().into_iter().flatten() {
            let text = |value: &Value| value.as_str().unwrap_or("").to_owned();
            routes.push(Route {
                request: id.clone(),
                example: text(&example["id"]),
                method: request["method"].as_str().unwrap_or("GET").to_owned(),
                path: path_of(request["url"].as_str().unwrap_or("")),
                status: example["status"].as_u64().unwrap_or(200),
                body: text(&example["body"]),
            });
        }
    }
    routes
}

fn collection<'a>(workspace: Option<&'a Value>, id: &str) -> Option<&'a Value> {
    workspace?["collections"]
        .as_array()?
        .iter()
        .find(|collection| collection["id"] == id)
}

/// Reads the saved mocks of the project just loaded.
pub(in crate::app) fn load(app: &mut App) {
    let (_, machine, secrets) = paths(app);
    let store = crate::secrets::WindowsSecretStore::new(secrets);
    let state =
        machine_state_lock().and_then(|_writer| dawsha_http::load_machine_state(&machine, &store));
    let rows = match state {
        Ok(state) => state["mocks"].as_array().cloned().unwrap_or_default(),
        Err(error) => {
            app.http.error = Some(error);
            return;
        }
    };
    app.http.mocks = Mocks {
        panels: rows
            .iter()
            .filter_map(|row| {
                let text = |key: &str| row[key].as_str().unwrap_or("").to_owned();
                Some(Panel {
                    id: row["id"].as_str()?.to_owned(),
                    name: text("name"),
                    collection_id: text("collectionId"),
                    port: row["port"].as_u64().unwrap_or(0).to_string(),
                    delay: row["delayMs"].as_u64().unwrap_or(0).to_string(),
                    ..Panel::default()
                })
            })
            .collect(),
        ..Mocks::default()
    };
    refresh(app);
}

fn rows(mocks: &Mocks) -> Vec<Value> {
    mocks
        .panels
        .iter()
        .map(|panel| {
            json!({"id": panel.id, "name": panel.name, "collectionId": panel.collection_id,
                "port": panel.port.parse::<u16>().unwrap_or(0),
                "delayMs": panel.delay.parse::<u64>().unwrap_or(0).min(3_600_000),
                "running": false})
        })
        .collect()
}

/// Writes the list at once, so what was typed last is what is kept.
fn keep(app: &mut App) {
    let (_, machine, secrets) = paths(app);
    let store = crate::secrets::WindowsSecretStore::new(secrets);
    let list = rows(&app.http.mocks);
    let written = machine_state_lock().and_then(|_writer| {
        let mut state = dawsha_http::load_machine_state(&machine, &store)?;
        state["mocks"] = Value::Array(list);
        dawsha_http::save_machine_state(&machine, &state, &store)
    });
    if let Err(error) = written {
        app.http.error = Some(error);
    }
}

/// Brings the panels up to date with the workspace and with what runs.
pub(in crate::app) fn refresh(app: &mut App) {
    let folder = folder(app);
    let hub = app.http_agents.hub.clone();
    let workspace = app.http.workspace.as_ref();
    for panel in &mut app.http.mocks.panels {
        let owner = collection(workspace, &panel.collection_id);
        panel.collection = owner
            .and_then(|c| c["name"].as_str())
            .unwrap_or("")
            .to_owned();
        panel.routes = owner.map(routes_of).unwrap_or_default();
        let live = hub.running_mock(&folder, &panel.id);
        panel.live = live.as_ref().map(|(_, mock)| mock.port);
        if let Some((manager, _)) = live {
            panel.hits = manager.log(&panel.id);
        }
        let route = panel.route().cloned();
        if route != panel.loaded {
            panel.path = route.as_ref().map(|r| r.path.clone()).unwrap_or_default();
            panel.body = text_editor::Content::with_text(route.as_ref().map_or("", |r| &r.body));
            panel.loaded = route;
        }
    }
}

fn start(app: &mut App, id: &str) {
    let Some(panel) = app.http.mocks.panel(id) else {
        return;
    };
    let mock = MockServer {
        id: panel.id.clone(),
        name: panel.name.clone(),
        collection_id: panel.collection_id.clone(),
        port: panel.port.parse().unwrap_or(0),
        delay_ms: panel.delay.parse().unwrap_or(0),
        running: false,
    };
    let folder = folder(app);
    let initial = collection(app.http.workspace.as_ref(), &mock.collection_id).cloned();
    let Some(initial) = initial else {
        app.http.error = Some("The mock's collection is unavailable.".to_owned());
        return;
    };
    let root = dawsha_http::workspace_root(app.http.owner.as_deref());
    match app
        .http_agents
        .hub
        .start_mock(&folder, mock, root, initial, false)
    {
        Ok(_) => app.http.error = None,
        Err(error) => app.http.error = Some(error),
    }
}

fn next_port(mocks: &Mocks) -> u16 {
    let mut port = FIRST_PORT;
    while mocks
        .panels
        .iter()
        .any(|panel| panel.port == port.to_string())
    {
        port += 1;
    }
    port
}

/// Changes the collection a mock serves and saves it.
fn edit_collection(
    app: &mut App,
    mock: &str,
    change: impl FnOnce(&mut Value) -> Result<(), String>,
) -> Task<Msg> {
    let Some(id) = app.http.mocks.panel(mock).map(|p| p.collection_id.clone()) else {
        return Task::none();
    };
    let found = app
        .http
        .workspace
        .as_mut()
        .and_then(|workspace| workspace["collections"].as_array_mut())
        .and_then(|all| all.iter_mut().find(|c| c["id"] == id.as_str()));
    let Some(found) = found else {
        return Task::none();
    };
    match change(found) {
        Ok(()) => save_workspace(app),
        Err(error) => {
            app.http.error = Some(error);
            Task::none()
        }
    }
}

/// Changes the request of the chosen route, leaving its folder as it is.
fn edit_route(app: &mut App, mock: &str, change: impl FnOnce(&mut Value, &str)) -> Task<Msg> {
    let Some(route) = app.http.mocks.panel(mock).and_then(Panel::route).cloned() else {
        return Task::none();
    };
    edit_collection(app, mock, |collection| {
        let request = collection["requests"]
            .get_mut(&route.request)
            .ok_or("The route's request was not found.")?;
        change(request, &route.example);
        Ok(())
    })
}

fn example<'a>(request: &'a mut Value, id: &str) -> Option<&'a mut Value> {
    request["examples"]
        .as_array_mut()?
        .iter_mut()
        .find(|example| example["id"] == id)
}

fn add_route(app: &mut App, mock: &str) -> Task<Msg> {
    let Some(panel) = app.http.mocks.panel(mock) else {
        return Task::none();
    };
    let mut n = panel.routes.len() + 1;
    while panel
        .routes
        .iter()
        .any(|route| route.path == format!("/api/route-{n}"))
    {
        n += 1;
    }
    let path = format!("/api/route-{n}");
    let request = super::fresh_id("req");
    let example = super::fresh_id("ex");
    let value = json!({"id": request, "name": format!("GET {path}"), "kind": "http",
        "method": "GET", "url": path, "params": [], "pathVariables": [], "headers": [],
        "body": {"type": "none"}, "auth": {"type": "inherit"},
        "scripts": {"preRequest": "", "postResponse": ""}, "settings": {},
        "examples": [{"id": example, "name": "Example", "status": 200,
            "headers": [{"key": "Content-Type", "value": "application/json", "enabled": true}],
            "body": "{\n  \"ok\": true\n}"}]});
    if let Some(panel) = app.http.mocks.panel_mut(mock) {
        panel.chosen = Some((request, example));
    }
    edit_collection(app, mock, |collection| {
        dawsha_http::save_request(collection, None, value)
    })
}

fn remove_route(app: &mut App, mock: &str) -> Task<Msg> {
    let Some(route) = app.http.mocks.panel(mock).and_then(Panel::route).cloned() else {
        return Task::none();
    };
    edit_collection(app, mock, |collection| {
        let examples = collection["requests"]
            .get_mut(&route.request)
            .and_then(|request| request["examples"].as_array_mut())
            .ok_or("The route's request was not found.")?;
        if examples.len() > 1 {
            examples.retain(|example| example["id"] != route.example.as_str());
            Ok(())
        } else {
            dawsha_http::delete_request(collection, &route.request)
        }
    })
}

/// Saves a "mock" environment pointing at the server.
fn use_as_environment(app: &mut App, mock: &str) -> Task<Msg> {
    let Some(port) = app
        .http
        .mocks
        .panel(mock)
        .and_then(|p| p.live.or_else(|| p.port.parse().ok()))
    else {
        return Task::none();
    };
    let url = format!("http://localhost:{port}");
    let Some(workspace) = app.http.workspace.as_mut() else {
        return Task::none();
    };
    let environment = json!({"id": super::fresh_id("env"), "name": "mock", "variables": [
        {"key": "baseUrl", "type": "default", "sharedValue": url, "currentValue": url,
            "enabled": true}]});
    match dawsha_http::save_environment(workspace, environment) {
        Ok(()) => {
            app.http.notice = Some(format!("Added environment \"mock\" with baseUrl = {url}"));
            save_workspace(app)
        }
        Err(error) => {
            app.http.error = Some(error);
            Task::none()
        }
    }
}

fn send_test(app: &App, mock: String) -> Task<Msg> {
    let Some((port, route)) = app
        .http
        .mocks
        .panel(&mock)
        .and_then(|p| Some((p.live?, p.route()?.clone())))
    else {
        return Task::none();
    };
    // A :parameter is filled in so the request reaches the route.
    let path: Vec<&str> = route
        .path
        .split('/')
        .map(|part| if part.starts_with(':') { "1" } else { part })
        .collect();
    let url = format!("http://127.0.0.1:{port}{}", path.join("/"));
    let method = route.method;
    crate::work::perform(
        async move {
            std::thread::spawn(move || {
                let started = std::time::Instant::now();
                let request = json!({"method": method, "url": url, "headers": [], "params": [],
                    "body": {"type": "none"}});
                let response =
                    dawsha_http::send_http_cancellable(&request, REPLY_LIMIT, None, None)?;
                Ok((
                    response["status"].as_u64().unwrap_or(0),
                    started.elapsed().as_millis(),
                    response["bodyText"].as_str().unwrap_or("").to_owned(),
                ))
            })
            .join()
            .unwrap_or_else(|_| Err("The test request stopped unexpectedly.".to_owned()))
            .map_err(|_: String| {
                format!("Could not reach http://localhost:{port}. Start the server first.")
            })
        },
        move |result| Msg::Http(HttpMsg::Mock(MockMsg::Replied(mock.clone(), result))),
    )
}

pub(super) fn update(app: &mut App, message: MockMsg) -> Task<Msg> {
    let task = match message {
        MockMsg::Menu(open) => {
            app.http.mocks.menu = open;
            Task::none()
        }
        MockMsg::New(id) => {
            app.http.mocks.menu = false;
            let name = collection(app.http.workspace.as_ref(), &id)
                .and_then(|c| c["name"].as_str())
                .unwrap_or("Collection")
                .to_owned();
            let port = next_port(&app.http.mocks).to_string();
            app.http.mocks.panels.push(Panel {
                id: super::fresh_id("mock"),
                name: format!("{name} mock"),
                collection_id: id,
                port,
                delay: "0".to_owned(),
                ..Panel::default()
            });
            keep(app);
            Task::none()
        }
        MockMsg::Toggle(id) => {
            if app.http.mocks.panel(&id).is_some_and(|p| p.live.is_some()) {
                let folder = folder(app);
                if let Err(error) = app.http_agents.hub.stop_mock(&folder, &id) {
                    app.http.error = Some(error);
                }
            } else {
                start(app, &id);
            }
            Task::none()
        }
        MockMsg::Port(id, text) => {
            let valid = text.is_empty() || text.parse::<u16>().is_ok();
            if let Some(panel) = app.http.mocks.panel_mut(&id).filter(|_| valid) {
                panel.port = text;
                keep(app);
            }
            Task::none()
        }
        MockMsg::Delay(id, text) => {
            let valid = text.is_empty() || text.parse::<u32>().is_ok_and(|ms| ms <= 3_600_000);
            if let Some(panel) = app.http.mocks.panel_mut(&id).filter(|_| valid) {
                panel.delay = text;
                keep(app);
            }
            Task::none()
        }
        MockMsg::CopyUrl(id) => match app.http.mocks.panel(&id) {
            Some(panel) => {
                let port = panel
                    .live
                    .map_or_else(|| panel.port.clone(), |p| p.to_string());
                let url = format!("http://localhost:{port}");
                app.http.notice = Some(format!("Copied {url}"));
                iced::clipboard::write(url)
            }
            None => Task::none(),
        },
        MockMsg::UseAsEnvironment(id) => use_as_environment(app, &id),
        MockMsg::AskDelete(id) => {
            app.http.mocks.delete = Some(id);
            Task::none()
        }
        MockMsg::ConfirmDelete => {
            if let Some(id) = app.http.mocks.delete.take() {
                let folder = folder(app);
                if let Err(error) = app.http_agents.hub.stop_mock(&folder, &id) {
                    app.http.error = Some(error);
                }
                app.http.mocks.panels.retain(|panel| panel.id != id);
                keep(app);
            }
            Task::none()
        }
        MockMsg::Select(id, request, example) => {
            if let Some(panel) = app.http.mocks.panel_mut(&id) {
                panel.chosen = Some((request, example));
                panel.reply = None;
            }
            Task::none()
        }
        MockMsg::AddRoute(id) => add_route(app, &id),
        MockMsg::List(list) => {
            app.http.mocks.list = list;
            Task::none()
        }
        MockMsg::Method(id, method) => {
            app.http.mocks.list = None;
            edit_route(app, &id, |request, _| request["method"] = json!(method))
        }
        MockMsg::Status(id, status) => {
            app.http.mocks.list = None;
            edit_route(app, &id, |request, chosen| {
                if let Some(example) = example(request, chosen) {
                    example["status"] = json!(status);
                }
            })
        }
        MockMsg::Path(id, path) => {
            if let Some(panel) = app.http.mocks.panel_mut(&id) {
                panel.path = path;
            }
            Task::none()
        }
        MockMsg::SavePath(id) => {
            let path = app.http.mocks.panel(&id).map(|p| p.path.clone());
            edit_route(app, &id, |request, _| {
                let url = request["url"].as_str().unwrap_or("").to_owned();
                request["url"] = json!(with_path(&url, &path.unwrap_or_default()));
            })
        }
        MockMsg::Body(id, action) => {
            if let Some(panel) = app.http.mocks.panel_mut(&id) {
                panel.body.perform(action);
            }
            Task::none()
        }
        MockMsg::SaveBody(id) => {
            let text = app.http.mocks.panel(&id).map(|p| p.body.text());
            let text = text.unwrap_or_default();
            let text = text.strip_suffix('\n').unwrap_or(&text).to_owned();
            edit_route(app, &id, |request, chosen| {
                if let Some(example) = example(request, chosen) {
                    example["body"] = json!(text);
                }
            })
        }
        MockMsg::AskRemoveRoute(id) => {
            app.http.mocks.remove_route = Some(id);
            Task::none()
        }
        MockMsg::ConfirmRemoveRoute => match app.http.mocks.remove_route.take() {
            Some(id) => remove_route(app, &id),
            None => Task::none(),
        },
        MockMsg::Cancel => {
            app.http.mocks.delete = None;
            app.http.mocks.remove_route = None;
            Task::none()
        }
        MockMsg::SendTest(id) => send_test(app, id),
        MockMsg::Replied(id, reply) => {
            if let Some(panel) = app.http.mocks.panel_mut(&id) {
                panel.reply = Some(reply);
            }
            Task::none()
        }
    };
    refresh(app);
    task
}
