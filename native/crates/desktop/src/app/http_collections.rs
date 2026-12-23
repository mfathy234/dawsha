//! Adds, moves, duplicates and deletes HTTP collections and requests.

use super::*;

pub(super) fn fresh_id(prefix: &str) -> String {
    format!(
        "{prefix}-{}-{}",
        std::process::id(),
        crate::services_ui::now_millis()
    )
}

pub(super) fn add_collection(app: &mut crate::app::App) -> Task<crate::app::Msg> {
    if app.http.request_is_new {
        app.http.error = Some("Save the new request before creating a collection.".to_owned());
        return Task::none();
    }
    let Some(workspace) = app.http.workspace.as_mut() else {
        return Task::none();
    };
    let id = fresh_id("collection");
    let collection = json!({"id":id,"name":"New collection","auth":{"type":"inherit"},"variables":[],"order":[],"folders":{},"requests":{}});
    if let Some(items) = workspace
        .get_mut("collections")
        .and_then(Value::as_array_mut)
    {
        items.push(collection);
        app.http.collection_id = Some(id.clone());
        app.http.expanded_collections.push(id);
        app.http.request_id = None;
        crate::app::http_editor::select_first_request(&mut app.http);
    }
    Task::batch([save_workspace(app), persist_tabs(app)])
}

pub(super) fn add_request(app: &mut crate::app::App) -> Task<crate::app::Msg> {
    crate::app::http_editor::store_active_tab(&mut app.http);
    let Some(workspace) = app.http.workspace.as_ref() else {
        return Task::none();
    };
    let collection_exists = workspace
        .get("collections")
        .and_then(Value::as_array)
        .and_then(|items| {
            items.iter().find(|item| {
                item.get("id").and_then(Value::as_str) == app.http.collection_id.as_deref()
            })
        })
        .is_some();
    if !collection_exists {
        app.http.collection_id = None;
    }
    let request = json!({"id":"draft","name":"New request","method":"GET","url":"","params":[],"headers":[],"auth":{"type":"inherit"},"body":{"type":"none","raw":""},"settings":{}});
    let draft_id = fresh_id("draft");
    app.http.request_id = None;
    app.http.request_tab_id = Some(draft_id.clone());
    app.http.open_requests.push(draft_id);
    app.http.request_is_new = true;
    app.http.request_is_dirty = false;
    app.http.request_name = "New request".to_owned();
    app.http.request_url.clear();
    app.http.request_method = "GET".to_owned();
    app.http.request_kind = "http".to_owned();
    app.http.header_count = 0;
    app.http.response = None;
    app.http.request_tab = RequestSection::Params;
    app.http.editor = text_editor::Content::with_text(&request.to_string());
    app.http.script_editor = text_editor::Content::new();
    crate::app::http_editor::select_section(&mut app.http);
    persist_tabs(app)
}

pub(super) fn duplicate_request(
    app: &mut crate::app::App,
    request_id: &str,
) -> Task<crate::app::Msg> {
    let owner = app
        .http
        .workspace
        .as_ref()
        .and_then(|workspace| collection_of(workspace, request_id))
        .and_then(|item| item["id"].as_str());
    let Some(owner) = owner.map(str::to_owned) else {
        app.http.error = Some("The request could not be found.".to_owned());
        return Task::none();
    };
    let Some(workspace) = app.http.workspace.as_mut() else {
        return Task::none();
    };
    let Some(collection) = workspace
        .get_mut("collections")
        .and_then(Value::as_array_mut)
        .and_then(|items| {
            items
                .iter_mut()
                .find(|item| item.get("id").and_then(Value::as_str) == Some(owner.as_str()))
        })
    else {
        app.http.error = Some("The selected collection was not found.".to_owned());
        return Task::none();
    };
    let Some(mut request) = collection
        .get("requests")
        .and_then(Value::as_object)
        .and_then(|items| items.get(request_id))
        .cloned()
    else {
        app.http.error = Some("The request could not be found.".to_owned());
        return Task::none();
    };
    let id = fresh_id("request");
    request["id"] = Value::String(id);
    let name = request
        .get("name")
        .and_then(Value::as_str)
        .unwrap_or("Request")
        .to_owned();
    request["name"] = Value::String(format!("{name} copy"));
    if let Err(error) = dawsha_http::save_request(collection, None, request) {
        app.http.error = Some(error);
        return Task::none();
    }
    app.http.request_menu = None;
    save_workspace(app)
}

pub(super) fn duplicate_collection(app: &mut crate::app::App) -> Task<crate::app::Msg> {
    let (Some(workspace), Some(id)) = (app.http.workspace.as_mut(), app.http.collection_id.clone())
    else {
        return Task::none();
    };
    let copy = fresh_id("collection");
    let name = format!(
        "{} copy",
        workspace
            .get("collections")
            .and_then(Value::as_array)
            .and_then(|items| items
                .iter()
                .find(|item| item.get("id").and_then(Value::as_str) == Some(&id)))
            .and_then(|item| item.get("name"))
            .and_then(Value::as_str)
            .unwrap_or("Collection")
    );
    if let Err(error) = dawsha_http::duplicate_collection(workspace, &id, &copy, &name) {
        app.http.error = Some(error);
    } else {
        app.http.collection_id = Some(copy);
        crate::app::http_editor::select_first_request(&mut app.http);
    }
    save_workspace(app)
}

pub(super) fn move_request(app: &mut crate::app::App) -> Task<crate::app::Msg> {
    let (Some(workspace), Some(collection_id), Some(request_id)) = (
        app.http.workspace.as_mut(),
        app.http.collection_id.clone(),
        app.http.request_id.clone(),
    ) else {
        return Task::none();
    };
    let Some(collection) = workspace
        .get_mut("collections")
        .and_then(Value::as_array_mut)
        .and_then(|items| {
            items
                .iter_mut()
                .find(|item| item.get("id").and_then(Value::as_str) == Some(&collection_id))
        })
    else {
        return Task::none();
    };
    let parent = if app.http.move_parent.trim().is_empty() {
        None
    } else {
        Some(app.http.move_parent.trim())
    };
    if let Err(error) = dawsha_http::move_item(collection, &request_id, parent, 0) {
        app.http.error = Some(error);
    }
    save_workspace(app)
}

pub(super) fn delete_request(app: &mut crate::app::App) -> Task<crate::app::Msg> {
    let Some((request_id, _)) = app.http.delete_request.take() else {
        return Task::none();
    };
    let Some(collection) = app
        .http
        .workspace
        .as_mut()
        .and_then(|workspace| workspace.get_mut("collections"))
        .and_then(Value::as_array_mut)
        .and_then(|items| {
            items
                .iter_mut()
                .find(|item| item["requests"].get(&request_id).is_some())
        })
    else {
        return Task::none();
    };
    if let Err(error) = dawsha_http::delete_request(collection, &request_id) {
        app.http.error = Some(error);
        return Task::none();
    }
    let socket = if app.http.ws_owner.as_deref() == Some(request_id.as_str()) {
        super::http_websocket::drop_socket(app)
    } else {
        Task::none()
    };
    app.http.request_tabs.remove(&request_id);
    app.http.open_requests.retain(|open| open != &request_id);
    if app.http.request_tab_id.as_deref() == Some(request_id.as_str()) {
        app.http.request_tab_id = None;
        app.http.request_id = None;
        app.http.request_is_dirty = false;
        match app.http.open_requests.last().cloned() {
            Some(next) => crate::app::http_editor::select_request(&mut app.http, &next),
            None => crate::app::http_editor::select_first_request(&mut app.http),
        }
    }
    Task::batch([socket, save_workspace(app)])
}

/// The collection that holds the request with this id.
pub(crate) fn collection_of<'a>(workspace: &'a Value, request_id: &str) -> Option<&'a Value> {
    workspace
        .get("collections")?
        .as_array()?
        .iter()
        .find(|item| item["requests"].get(request_id).is_some())
}
