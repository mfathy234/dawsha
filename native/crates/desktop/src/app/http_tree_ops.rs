//! What the request tree and the tabs do besides opening: dragging rows, new requests in folders, the save dialog,
//! pasting a curl command, finding and the way back to a session.

use super::folders::Naming;
use super::http_collections::fresh_id;
use super::{persist_tabs, save_workspace, HttpMsg, HttpPage};
use crate::app::{App, Layout, Msg};
use dawsha_core::ids::SessionId;
use iced::Task;
use serde_json::{json, Value};

/// Id of the "Find requests" field.
pub fn search_id() -> iced::widget::Id {
    iced::widget::Id::new("http-find")
}

/// The session HTTP was opened from.
#[derive(Debug, Clone)]
pub struct ReturnTo {
    pub layout: Layout,
    pub session: SessionId,
    pub label: String,
}

/// A request that still needs a place before it can be saved.
#[derive(Debug, Clone)]
pub struct SaveAs {
    pub name: String,
    pub targets: Vec<(String, String, Option<String>)>,
    /// Index into `targets`; past the end is a new collection.
    pub chosen: usize,
    pub collection_name: String,
    pub list_open: bool,
}

#[derive(Debug, Clone)]
pub enum TreeMsg {
    /// Makes a request in this folder and asks its name.
    NewIn(String, String),
    RenameRequest(String, String),
    /// A row was pressed: collection and item.
    Press(String, String),
    /// The button was let go over a row.
    Release(String, String),
    /// The pointer left the tree.
    Left,
    SaveName(String),
    SaveList(bool),
    SaveTarget(usize),
    SaveCollectionName(String),
    SaveConfirm,
    SaveCancel,
    PasteCurl,
    Pasted(Option<String>),
    /// Ctrl+P.
    Find,
    /// Goes back to the session HTTP was opened from.
    Return,
}

/// Remembers the session in front when HTTP is opened from the sessions.
pub(in crate::app) fn remember_return(app: &mut App, to: Layout) {
    if to != Layout::Http || app.layout == Layout::Http {
        return;
    }
    app.http.return_to = crate::commands::is_sessions(app.layout)
        .then(|| app.panes.get(app.focused))
        .flatten()
        .map(|pane| ReturnTo {
            layout: app.layout,
            session: pane.snapshot.session,
            label: pane.name.clone(),
        });
}

fn collection_mut<'a>(workspace: &'a mut Value, id: &str) -> Option<&'a mut Value> {
    workspace["collections"]
        .as_array_mut()?
        .iter_mut()
        .find(|collection| collection["id"] == id)
}

fn parent_of(collection: &Value, item: &str) -> Option<String> {
    collection["folders"]
        .as_object()?
        .iter()
        .find(|(_, folder)| {
            folder["order"]
                .as_array()
                .is_some_and(|order| order.iter().any(|id| id == item))
        })
        .map(|(id, _)| id.clone())
}

/// Places the dragged item: into a folder or collection, or before a request.
fn drop_on(app: &mut App, collection_id: &str, item: &str, target: &str) -> Task<Msg> {
    let Some(collection) = app
        .http
        .workspace
        .as_mut()
        .and_then(|workspace| collection_mut(workspace, collection_id))
    else {
        return Task::none();
    };
    let folder = collection["folders"].get(target).is_some();
    let parent = if folder {
        Some(target.to_owned())
    } else if target == collection_id {
        None
    } else {
        parent_of(collection, target)
    };
    let order = match &parent {
        Some(parent) => &collection["folders"][parent.as_str()]["order"],
        None => &collection["order"],
    };
    let ids: Vec<&str> = order
        .as_array()
        .into_iter()
        .flatten()
        .filter_map(Value::as_str)
        .filter(|id| *id != item)
        .collect();
    let index = ids.iter().position(|id| *id == target).unwrap_or(ids.len());
    match dawsha_http::move_item(collection, item, parent.as_deref(), index) {
        Ok(()) => save_workspace(app),
        Err(error) => {
            app.http.error = Some(error);
            Task::none()
        }
    }
}

fn new_in(app: &mut App, collection_id: String, folder: String) -> Task<Msg> {
    app.http.request_menu = None;
    let id = fresh_id("request");
    let Some(collection) = app
        .http
        .workspace
        .as_mut()
        .and_then(|workspace| collection_mut(workspace, &collection_id))
    else {
        return Task::none();
    };
    let request = json!({"id": id, "name": "New request", "kind": "http", "method": "GET",
        "url": "", "params": [], "headers": [], "auth": {"type": "inherit"},
        "body": {"type": "none"}, "settings": {}, "examples": []});
    if let Err(error) = dawsha_http::save_request(collection, Some(&folder), request) {
        app.http.error = Some(error);
        return Task::none();
    }
    app.http.naming = Some(Naming {
        collection: collection_id.clone(),
        folder: None,
        name: "New request".to_owned(),
        request: Some(id.clone()),
    });
    let saved = save_workspace(app);
    let opened = super::update(app, HttpMsg::SelectRequestInCollection(collection_id, id));
    Task::batch([saved, opened])
}

/// The collections and folders a request can be saved into.
fn targets(workspace: &Value) -> Vec<(String, String, Option<String>)> {
    fn walk(
        collection: &Value,
        order: &Value,
        trail: &str,
        out: &mut Vec<(String, String, Option<String>)>,
        depth: usize,
    ) {
        for id in order
            .as_array()
            .into_iter()
            .flatten()
            .filter_map(Value::as_str)
        {
            let folder = &collection["folders"][id];
            let Some(name) = folder["name"].as_str().filter(|_| depth < 16) else {
                continue;
            };
            let trail = format!("{trail} / {name}");
            let owner = collection["id"].as_str().unwrap_or("").to_owned();
            out.push((trail.clone(), owner, Some(id.to_owned())));
            walk(collection, &folder["order"], &trail, out, depth + 1);
        }
    }
    let mut out = Vec::new();
    for collection in workspace["collections"].as_array().into_iter().flatten() {
        let name = collection["name"].as_str().unwrap_or("Collection");
        let id = collection["id"].as_str().unwrap_or("").to_owned();
        out.push((name.to_owned(), id, None));
        walk(collection, &collection["order"], name, &mut out, 0);
    }
    out
}

/// Asks where a request without a collection goes.
pub(super) fn ask_save(app: &mut App) {
    let Some(workspace) = app.http.workspace.as_ref() else {
        return;
    };
    app.http.save_as = Some(SaveAs {
        name: app.http.request_name.clone(),
        targets: targets(workspace),
        chosen: 0,
        collection_name: String::new(),
        list_open: false,
    });
}

fn confirm_save(app: &mut App) -> Task<Msg> {
    let Some(mut ask) = app.http.save_as.take() else {
        return Task::none();
    };
    let name = ask.name.trim().to_owned();
    let new_collection = ask.chosen >= ask.targets.len();
    if name.is_empty() || new_collection && ask.collection_name.trim().is_empty() {
        app.http.save_as = Some(ask);
        return Task::none();
    }
    let (collection, folder) = if new_collection {
        let id = fresh_id("collection");
        let collection = json!({"id": id, "name": ask.collection_name.trim(),
            "auth": {"type": "inherit"}, "variables": [], "order": [], "folders": {},
            "requests": {}});
        let Some(all) = app
            .http
            .workspace
            .as_mut()
            .and_then(|workspace| workspace["collections"].as_array_mut())
        else {
            return Task::none();
        };
        all.push(collection);
        app.http.expanded_collections.push(id.clone());
        (id, None)
    } else {
        let (_, collection, folder) = ask.targets.swap_remove(ask.chosen);
        (collection, folder)
    };
    app.http.request_name = name.clone();
    if let Ok(mut request) = serde_json::from_str::<Value>(&app.http.editor.text()) {
        request["name"] = json!(name);
        app.http.editor = iced::widget::text_editor::Content::with_text(&request.to_string());
    }
    app.http.collection_id = Some(collection);
    super::save_into(app, folder)
}

fn rename_request(app: &mut App, collection: String, id: String) {
    app.http.request_menu = None;
    let name = app
        .http
        .workspace
        .as_mut()
        .and_then(|workspace| collection_mut(workspace, &collection))
        .and_then(|c| c["requests"][id.as_str()]["name"].as_str())
        .unwrap_or("Request")
        .to_owned();
    app.http.naming = Some(Naming {
        collection,
        folder: None,
        name,
        request: Some(id),
    });
}

/// Writes the new name of a request into its collection and into any tab that holds it.
pub(super) fn apply_request_name(
    app: &mut App,
    collection: &str,
    id: &str,
    name: &str,
) -> Task<Msg> {
    if let Some(found) = app
        .http
        .workspace
        .as_mut()
        .and_then(|workspace| collection_mut(workspace, collection))
        .and_then(|c| c["requests"].get_mut(id))
    {
        found["name"] = json!(name);
    }
    let renamed = |text: &str| {
        let mut request: Value = serde_json::from_str(text).ok()?;
        request["name"] = json!(name);
        Some(request.to_string())
    };
    if let Some(tab) = app.http.request_tabs.get_mut(id) {
        if let Some(text) = renamed(&tab.editor_text) {
            tab.editor_text = text;
        }
    }
    if app.http.request_tab_id.as_deref() == Some(id) {
        app.http.request_name = name.to_owned();
        if let Some(text) = renamed(&app.http.editor.text()) {
            app.http.editor = iced::widget::text_editor::Content::with_text(&text);
        }
    }
    Task::batch([save_workspace(app), persist_tabs(app)])
}

pub(super) fn update(app: &mut App, message: TreeMsg) -> Task<Msg> {
    match message {
        TreeMsg::NewIn(collection, folder) => return new_in(app, collection, folder),
        TreeMsg::RenameRequest(collection, id) => rename_request(app, collection, id),
        TreeMsg::Press(collection, id) => app.http.drag = Some((collection, id)),
        TreeMsg::Release(collection, target) => {
            let Some((from, item)) = app.http.drag.take() else {
                return Task::none();
            };
            if item != target {
                return if from == collection {
                    drop_on(app, &collection, &item, &target)
                } else {
                    Task::none()
                };
            }
            let request = app.http.workspace.as_ref().is_some_and(|workspace| {
                workspace["collections"]
                    .as_array()
                    .into_iter()
                    .flatten()
                    .any(|c| c["requests"].get(&target).is_some())
            });
            let open = if request {
                HttpMsg::SelectRequestInCollection(collection, target)
            } else {
                HttpMsg::ToggleCollection(target)
            };
            return super::update(app, open);
        }
        TreeMsg::Left => app.http.drag = None,
        TreeMsg::SaveName(name) => {
            if let Some(ask) = &mut app.http.save_as {
                ask.name = name;
            }
        }
        TreeMsg::SaveList(open) => {
            if let Some(ask) = &mut app.http.save_as {
                ask.list_open = open;
            }
        }
        TreeMsg::SaveTarget(chosen) => {
            if let Some(ask) = &mut app.http.save_as {
                ask.chosen = chosen;
                ask.list_open = false;
            }
        }
        TreeMsg::SaveCollectionName(name) => {
            if let Some(ask) = &mut app.http.save_as {
                ask.collection_name = name;
            }
        }
        TreeMsg::SaveConfirm => return confirm_save(app),
        TreeMsg::SaveCancel => app.http.save_as = None,
        TreeMsg::PasteCurl => {
            let shown = crate::app::update(app, Msg::SetLayout(Layout::Http));
            let read =
                iced::clipboard::read().map(|text| Msg::Http(HttpMsg::Tree(TreeMsg::Pasted(text))));
            return Task::batch([shown, read]);
        }
        TreeMsg::Pasted(text) => match text.filter(|text| super::import::is_curl(text)) {
            Some(text) => {
                app.http.curl_prompt = Some(text);
                return super::import::submit_curl(app);
            }
            None => {
                app.http.notice = Some("The clipboard does not hold a curl command.".to_owned());
            }
        },
        TreeMsg::Find => {
            app.http.page = HttpPage::Collections;
            return iced::widget::operation::focus(search_id());
        }
        TreeMsg::Return => {
            if let Some(back) = app.http.return_to.take() {
                let shown = crate::app::update(app, Msg::SetLayout(back.layout));
                let at = app
                    .panes
                    .iter()
                    .position(|pane| pane.snapshot.session == back.session);
                let focused =
                    at.map_or_else(Task::none, |at| crate::app::update(app, Msg::Focus(at)));
                return Task::batch([shown, focused]);
            }
        }
    }
    Task::none()
}
