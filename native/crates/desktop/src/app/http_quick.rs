//! The quick request line of the Side panel's HTTP tab: a URL, a curl or the name of a saved request, sent from the
//! session without touching what the HTTP screen has open.

use super::http_update_runtime::history_entry;
use super::*;
use dawsha_core::ids::SessionId;
use iced::widget::text_editor;
use std::collections::{BTreeMap, HashSet};
use std::sync::atomic::AtomicBool;

pub const METHODS: [&str; 7] = ["GET", "POST", "PUT", "PATCH", "DELETE", "HEAD", "OPTIONS"];

/// The most saved names offered while typing.
const SUGGESTED: usize = 5;

/// The line's text and what goes with it.
#[derive(Default)]
pub struct Quick {
    pub text: String,
    method: Option<&'static str>,
    pub method_open: bool,
    pub env_open: bool,
    /// The calls of the list that show their response.
    pub open: HashSet<String>,
    /// The call whose HTML response fills the tab.
    pub preview: Option<String>,
    pub hint: String,
    pub failed: bool,
    /// What a pasted curl carried besides what is typed, and its secrets.
    draft: Option<Draft>,
    /// The headers and body editor is open.
    pub expanded: bool,
    /// Header names and values sent with the next request.
    pub headers: Vec<(String, String)>,
    /// The raw body typed for the next request.
    pub body: text_editor::Content,
    /// A pasted body that is not raw text; it is sent as it came.
    pub kept_body: Option<String>,
    cancel: Option<Arc<AtomicBool>>,
    /// When the running send began.
    pub started: Option<std::time::Instant>,
    seq: u64,
    /// The project what is typed here belongs to.
    project: Option<Option<String>>,
}

#[derive(Clone)]
struct Draft {
    request: Value,
    secrets: BTreeMap<String, String>,
}

impl Quick {
    pub fn method(&self) -> &'static str {
        self.method.unwrap_or("GET")
    }

    /// The editor shows while asked for, or while there is something in it.
    pub fn detail_shown(&self) -> bool {
        self.expanded || self.filled()
    }

    pub fn filled(&self) -> bool {
        !self.headers.is_empty() || !self.body.text().trim().is_empty() || self.kept_body.is_some()
    }

    fn clear_detail(&mut self) {
        self.headers.clear();
        self.body = text_editor::Content::new();
        self.kept_body = None;
    }

    /// Puts the edited headers and body on a request made from the line.
    fn dress(&self, request: &mut Value) {
        request["headers"] = self
            .headers
            .iter()
            .filter(|(key, _)| !key.trim().is_empty())
            .map(|(key, value)| json!({"key": key.trim(), "value": value, "enabled": true}))
            .collect();
        if self.kept_body.is_some() {
            return;
        }
        let text = self.body.text();
        let text = text.strip_suffix('\n').unwrap_or(&text);
        let language = request["body"]["language"]
            .as_str()
            .unwrap_or("text")
            .to_owned();
        request["body"] = if text.is_empty() {
            json!({"type": "none"})
        } else {
            json!({"type": "raw", "language": language, "text": text})
        };
    }

    pub fn sending(&self) -> bool {
        self.cancel.is_some()
    }

    /// Drops the line, with the secrets of a pasted curl, when another project's session is shown. A request on its
    /// way goes on and is kept in the project it was made in.
    pub(super) fn move_to(&mut self, folder: &Option<String>) {
        if self
            .project
            .replace(folder.clone())
            .is_none_or(|before| before == *folder)
        {
            return;
        }
        *self = Self {
            seq: self.seq,
            cancel: self.cancel.take(),
            project: self.project.take(),
            ..Self::default()
        };
    }

    pub(in crate::app) fn say(&mut self, hint: impl Into<String>, failed: bool) {
        self.hint = hint.into();
        self.failed = failed;
    }
}

#[derive(Debug, Clone)]
pub enum QuickMsg {
    Text(String),
    Pasted(String),
    MethodMenu(bool),
    Method(&'static str),
    /// Shows or hides the headers and body editor.
    Detail,
    AddHeader,
    HeaderName(usize, String),
    HeaderValue(usize, String),
    RemoveHeader(usize),
    Body(text_editor::Action),
    EnvMenu(bool),
    Environment(Option<String>),
    Send(SessionId),
    Cancel,
    Done(Box<Done>),
    /// The session's project was read.
    Loaded(Box<super::session::Loaded>),
    /// Shows or hides the response of a listed call.
    Call(String),
    Preview(Option<String>),
    /// Opens a listed call on the HTTP screen.
    OpenCall(String),
    /// Opens the HTTP screen on the session's project.
    OpenProject(Option<String>),
}

/// What a finished quick send brings back.
#[derive(Debug, Clone)]
pub struct Done {
    seq: u64,
    pane: String,
    request_id: Option<String>,
    send: SendDone,
}

fn is_curl(text: &str) -> bool {
    let mut words = text.split_whitespace();
    words.next().is_some_and(|word| {
        word.eq_ignore_ascii_case("curl") || word.eq_ignore_ascii_case("curl.exe")
    }) && words.next().is_some()
}

/// A pasted curl reaches a one-line field without its line breaks, leaving the `\` that joined them.
fn joined(text: &str) -> String {
    text.split(' ')
        .filter(|word| *word != "\\")
        .map(|word| {
            word.strip_prefix("\\-")
                .map_or_else(|| word.to_owned(), |rest| format!("-{rest}"))
        })
        .collect::<Vec<_>>()
        .join(" ")
}

/// The saved requests of the workspace as (collection, id, name).
fn saved(workspace: &Value) -> Vec<(String, String, String)> {
    let mut all = Vec::new();
    for collection in workspace["collections"].as_array().into_iter().flatten() {
        let Some(id) = collection["id"].as_str() else {
            continue;
        };
        for (request, value) in collection["requests"].as_object().into_iter().flatten() {
            if let Some(name) = value["name"].as_str() {
                all.push((id.to_owned(), request.clone(), name.to_owned()));
            }
        }
    }
    all
}

fn is_address(text: &str) -> bool {
    let lower = text.to_lowercase();
    ["http://", "https://", "{{", "/"]
        .iter()
        .any(|start| lower.starts_with(start))
}

/// The saved names that hold what is typed.
pub fn suggestions(state: &HttpState, workspace: Option<&Value>) -> Vec<String> {
    let text = state.quick.text.trim().to_lowercase();
    let Some(workspace) = workspace else {
        return Vec::new();
    };
    if text.is_empty() || is_address(&text) || text.starts_with("curl") {
        return Vec::new();
    }
    saved(workspace)
        .into_iter()
        .map(|(_, _, name)| name)
        .filter(|name| name.to_lowercase().contains(&text) && name.to_lowercase() != text)
        .take(SUGGESTED)
        .collect()
}

/// What the line asks to send.
struct Planned {
    request: Value,
    collection_id: Option<String>,
    secrets: BTreeMap<String, String>,
}

fn saved_named(workspace: &Value, text: &str) -> Option<Planned> {
    if is_address(text) || text.contains('.') {
        return None;
    }
    let lower = text.to_lowercase();
    let all = saved(workspace);
    let (collection, id, _) = all
        .iter()
        .find(|item| item.2.to_lowercase() == lower)
        .or_else(|| {
            all.iter()
                .find(|item| item.2.to_lowercase().starts_with(&lower))
        })?;
    let request = workspace["collections"]
        .as_array()?
        .iter()
        .find(|item| item["id"].as_str() == Some(collection.as_str()))?["requests"][id.as_str()]
    .clone();
    Some(Planned {
        request,
        collection_id: Some(collection.clone()),
        secrets: BTreeMap::new(),
    })
}

fn plan(workspace: &Value, quick: &Quick, text: &str) -> Result<Planned, String> {
    if is_curl(text) {
        let parsed = dawsha_http::parse_curl(&joined(text), false)?;
        return Ok(Planned {
            request: parsed.request,
            collection_id: None,
            secrets: parsed.secrets,
        });
    }
    let typed = text
        .split_once(char::is_whitespace)
        .and_then(|(first, rest)| {
            let method = METHODS.iter().find(|m| m.eq_ignore_ascii_case(first))?;
            Some((*method, rest.trim()))
        });
    if typed.is_none() {
        if let Some(found) = saved_named(workspace, text) {
            return Ok(found);
        }
    }
    let (method, url) = typed.unwrap_or((quick.method(), text));
    let (mut request, secrets) = quick.draft.as_ref().map_or_else(
        || {
            let blank = json!({"kind":"http","params":[],"pathVariables":[],"headers":[],
                "body":{"type":"none"},"auth":{"type":"none"},
                "scripts":{"preRequest":"","postResponse":""}});
            (blank, BTreeMap::new())
        },
        |draft| (draft.request.clone(), draft.secrets.clone()),
    );
    request["id"] = json!(fresh_id("request"));
    request["name"] = json!(url);
    request["method"] = json!(method);
    request["url"] = json!(url);
    quick.dress(&mut request);
    Ok(Planned {
        request,
        collection_id: None,
        secrets,
    })
}

fn pasted(app: &mut crate::app::App, text: String) {
    let quick = &mut app.http.quick;
    if !is_curl(&text) {
        quick.text = text;
        return;
    }
    match dawsha_http::parse_curl(&joined(&text), false) {
        Ok(parsed) => {
            let method = parsed.request["method"].as_str().unwrap_or("GET");
            quick.method = METHODS.into_iter().find(|m| *m == method);
            quick.text = parsed.request["url"].as_str().unwrap_or("").to_owned();
            quick.clear_detail();
            quick.expanded = false;
            for header in parsed.request["headers"].as_array().into_iter().flatten() {
                if header["enabled"].as_bool() != Some(false) {
                    let text = |key: &str| header[key].as_str().unwrap_or("").to_owned();
                    quick.headers.push((text("key"), text("value")));
                }
            }
            let body = &parsed.request["body"];
            match body["type"].as_str() {
                Some("raw") => {
                    quick.body =
                        text_editor::Content::with_text(body["text"].as_str().unwrap_or(""));
                }
                Some("none") | None => {}
                Some(other) => quick.kept_body = Some(other.to_owned()),
            }
            quick.draft = Some(Draft {
                request: parsed.request,
                secrets: parsed.secrets,
            });
            quick.say(
                "Edit the headers and body if you want, then press Send.",
                false,
            );
        }
        Err(error) => {
            quick.text = text;
            quick.say(error, true);
        }
    }
}

fn send(app: &mut crate::app::App, session: SessionId) -> Task<crate::app::Msg> {
    let text = app.http.quick.text.trim().to_owned();
    if text.is_empty() || app.http.quick.sending() {
        return Task::none();
    }
    let folder = super::session::folder_of(app, session);
    // A line typed for another project is never sent with this one's secrets.
    app.http.quick.move_to(&folder);
    if app.http.quick.text.trim() != text {
        return Task::none();
    }
    // The history is written whole, so nothing is sent before it has been read.
    let Some(workspace) = super::session::workspace(&app.http, &folder).cloned() else {
        return Task::none();
    };
    let planned = match plan(&workspace, &app.http.quick, &text) {
        Ok(planned) => planned,
        Err(error) => {
            app.http.quick.say(error, true);
            return Task::none();
        }
    };
    if planned.request["url"].as_str().is_none_or(str::is_empty) {
        app.http.quick.say("That request has no URL.", true);
        return Task::none();
    }
    let trust = dawsha_http::script_trust(
        &workspace,
        planned.collection_id.as_deref(),
        &planned.request,
    );
    let scripts = match trust {
        dawsha_http::ScriptTrust::Run => true,
        dawsha_http::ScriptTrust::Skip => false,
        dawsha_http::ScriptTrust::Ask { .. } => {
            app.http.quick.say(
                "This request runs scripts you have not trusted yet. Send it once from the HTTP screen first.",
                true,
            );
            return Task::none();
        }
    };
    let body_cap = app.settings.http.body_cap;
    let cancel = Arc::new(AtomicBool::new(false));
    let signal = Arc::clone(&cancel);
    app.http.quick.seq = app.http.quick.seq.wrapping_add(1);
    app.http.quick.cancel = Some(cancel);
    app.http.quick.started = Some(std::time::Instant::now());
    app.http.quick.say("", false);
    let seq = app.http.quick.seq;
    let pane = session.0.to_string();
    let environment_id = crate::app::http_run::active_environment(&workspace);
    let mut cookies = if super::session::on_screen(&app.http, &folder) {
        crate::app::http_run::jar(&app.http)
    } else {
        app.http
            .side
            .cookies
            .iter()
            .filter_map(cookie_from_value)
            .collect()
    };
    let project_dir = folder;
    crate::work::perform(
        async move {
            std::thread::spawn(move || {
                let Planned {
                    request,
                    collection_id,
                    secrets: variables,
                } = planned;
                let mut after = workspace.clone();
                let done = dawsha_http::run_exchange(
                    &dawsha_http::Exchange {
                        request: &request,
                        collection_id: collection_id.as_deref(),
                        environment_id: environment_id.as_deref(),
                        variables: &variables,
                        scripts,
                        body_cap_bytes: body_cap,
                        project_dir: project_dir.as_deref(),
                        cancelled: Some(&signal),
                    },
                    &mut after,
                    &mut cookies,
                );
                // A token moved out of a curl is not one of the workspace's secrets, so it is masked here.
                let mut secrets = done.secrets;
                secrets.extend(variables.into_values().filter(|value| !value.is_empty()));
                Box::new(Done {
                    seq,
                    pane,
                    request_id: request["id"].as_str().map(str::to_owned),
                    send: SendDone {
                        seq,
                        response: done
                            .response
                            .map(|response| dawsha_http::mask_secrets(&response, &secrets))
                            .map_err(|error| dawsha_http::mask_text(&error, &secrets)),
                        request: dawsha_http::mask_secrets(&done.request, &secrets),
                        secrets,
                        effects: Effects {
                            owner: project_dir,
                            before: workspace,
                            after,
                            collection_id,
                            environment_id,
                        },
                        cookies: cookies
                            .iter()
                            .map(crate::app::http_run::cookie_value)
                            .collect(),
                    },
                })
            })
            .join()
            .ok()
        },
        |done| {
            crate::app::Msg::Http(HttpMsg::Quick(
                done.map_or(QuickMsg::Cancel, QuickMsg::Done),
            ))
        },
    )
}

fn outcome(response: &Value) -> String {
    let status = response["status"].as_u64().unwrap_or_default();
    let words = response["statusText"].as_str().unwrap_or_default();
    let took = response["timing"]["totalMs"].as_f64().unwrap_or_default();
    format!("Sent. {status} {words} in {took:.0} ms")
}

fn done(app: &mut crate::app::App, done: Done) -> Task<crate::app::Msg> {
    if done.seq != app.http.quick.seq || !app.http.quick.sending() {
        return Task::none();
    }
    app.http.quick.cancel = None;
    let SendDone {
        response,
        request,
        secrets,
        effects,
        cookies,
        ..
    } = done.send;
    let line_is_there = app.http.quick.project.as_ref() == Some(&effects.owner);
    let response = response.unwrap_or_else(|error| json!({"error": error}));
    if line_is_there {
        match response["error"].as_str() {
            Some(error) => app.http.quick.say(error.to_owned(), true),
            None => app.http.quick.say(outcome(&response), false),
        }
    }
    let entry = history_entry(
        &response,
        &request,
        &secrets,
        (done.request_id, effects.collection_id.clone()),
        Some(&done.pane),
    );
    let side = &mut app.http.side;
    if side.folder.as_ref() == Some(&effects.owner) && side.workspace.is_some() {
        side.workspace = Some(effects.after.clone());
        side.cookies.clone_from(&cookies);
        side.history.insert(0, entry.clone());
    }
    super::detached::keep_send(app, effects, entry, cookies)
}

/// A call of another project moves the screen there first, so it is never filled with this project's secrets.
fn open_elsewhere(app: &mut crate::app::App, id: &str) -> Task<crate::app::Msg> {
    let Some(folder) = app.http.side.folder.clone() else {
        return Task::none();
    };
    let Some(entry) = app
        .http
        .side
        .history
        .iter()
        .find(|entry| entry["id"].as_str() == Some(id))
    else {
        return Task::none();
    };
    let of = |key: &str| entry[key].as_str().map(str::to_owned);
    let saved_request = of("collectionId")
        .zip(of("requestId"))
        .filter(|(collection, request)| {
            app.http.side.workspace.as_ref().is_some_and(|workspace| {
                saved(workspace)
                    .iter()
                    .any(|item| &item.0 == collection && &item.1 == request)
            })
        });
    match saved_request {
        Some((collection, request)) => {
            app.http.page = HttpPage::Collections;
            app.http.open_after_load = Some((folder.clone(), collection, request));
        }
        None => app.http.call_after_load = Some((folder.clone(), id.to_owned())),
    }
    let shown = crate::app::update(app, crate::app::Msg::SetLayout(crate::app::Layout::Http));
    let switched = super::update(app, HttpMsg::SwitchWorkspace(folder));
    Task::batch([shown, switched])
}

pub(super) fn open_call(app: &mut crate::app::App, id: &str) -> Task<crate::app::Msg> {
    let Some(entry) = app
        .http
        .history
        .iter()
        .find(|entry| entry["id"].as_str() == Some(id))
    else {
        return open_elsewhere(app, id);
    };
    let of = |key: &str| entry[key].as_str().map(str::to_owned);
    let saved_request = of("collectionId")
        .zip(of("requestId"))
        .filter(|(collection, request)| {
            app.http.workspace.as_ref().is_some_and(|workspace| {
                saved(workspace)
                    .iter()
                    .any(|item| &item.0 == collection && &item.1 == request)
            })
        });
    let shown = crate::app::update(app, crate::app::Msg::SetLayout(crate::app::Layout::Http));
    let opened = match saved_request {
        Some((collection, request)) => {
            app.http.page = HttpPage::Collections;
            super::update(app, HttpMsg::SelectRequestInCollection(collection, request))
        }
        None => {
            // The filters are cleared, so the call is in the list.
            app.http.history_search.clear();
            app.http.history_status.clear();
            app.http.history_method.clear();
            app.http.history_who.clear();
            super::update(app, HttpMsg::SelectHistory(id.to_owned()))
        }
    };
    Task::batch([shown, opened])
}

/// Whether a kept response is a page the preview can draw.
pub fn previewable(response: &Value) -> bool {
    response["error"].is_null()
        && response["contentType"]
            .as_str()
            .is_some_and(|kind| kind.contains("html"))
        && response["bodyText"]
            .as_str()
            .is_some_and(|body| !body.is_empty())
}

/// The call of `session` being previewed. A request waiting for an answer comes before it.
pub fn previewed(app: &crate::app::App, session: SessionId) -> Option<&Value> {
    let id = app.http.quick.preview.as_deref()?;
    let pane = session.0.to_string();
    let waiting = app.http_agents.hub.waiting();
    if waiting.iter().any(|one| one.approval.pane_id == pane) {
        return None;
    }
    super::session::calls(&app.http, &pane)
        .into_iter()
        .find(|entry| entry["id"].as_str() == Some(id) && previewable(&entry["response"]))
}

pub(super) fn update(app: &mut crate::app::App, message: QuickMsg) -> Task<crate::app::Msg> {
    let quick = &mut app.http.quick;
    match message {
        QuickMsg::Text(text) => {
            if text.is_empty() {
                quick.draft = None;
                quick.clear_detail();
                quick.say("", false);
            }
            quick.text = text;
        }
        QuickMsg::Pasted(text) => pasted(app, text),
        QuickMsg::MethodMenu(open) => quick.method_open = open,
        QuickMsg::Method(method) => {
            quick.method = Some(method);
            quick.method_open = false;
        }
        QuickMsg::Detail => quick.expanded = !quick.expanded,
        QuickMsg::AddHeader => quick.headers.push((String::new(), String::new())),
        QuickMsg::HeaderName(at, name) => {
            if let Some(header) = quick.headers.get_mut(at) {
                header.0 = name;
            }
        }
        QuickMsg::HeaderValue(at, value) => {
            if let Some(header) = quick.headers.get_mut(at) {
                header.1 = value;
            }
        }
        QuickMsg::RemoveHeader(at) => {
            if at < quick.headers.len() {
                quick.headers.remove(at);
            }
        }
        QuickMsg::Body(action) => quick.body.perform(action),
        QuickMsg::EnvMenu(open) => quick.env_open = open,
        QuickMsg::Environment(id) => {
            quick.env_open = false;
            let folder = quick
                .project
                .clone()
                .unwrap_or_else(|| app.http.owner.clone());
            return super::session::set_environment(app, folder, id);
        }
        QuickMsg::Send(session) => return send(app, session),
        QuickMsg::Cancel => {
            if let Some(cancel) = quick.cancel.take() {
                cancel.store(true, Ordering::Relaxed);
                quick.say("Request cancelled.", false);
            }
        }
        QuickMsg::Done(answer) => return done(app, *answer),
        QuickMsg::Loaded(answer) => super::session::loaded(app, *answer),
        QuickMsg::Call(id) => {
            if !quick.open.remove(&id) {
                quick.open.insert(id);
            }
        }
        QuickMsg::Preview(id) => quick.preview = id,
        QuickMsg::OpenCall(id) => return open_call(app, &id),
        QuickMsg::OpenProject(folder) => {
            let shown =
                crate::app::update(app, crate::app::Msg::SetLayout(crate::app::Layout::Http));
            if folder == app.http.owner {
                return shown;
            }
            return Task::batch([shown, super::update(app, HttpMsg::SwitchWorkspace(folder))]);
        }
    }
    Task::none()
}
