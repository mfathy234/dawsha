//! "Edit first": an agent's waiting request opened on the HTTP screen, to be sent by the person.

use super::{HttpMsg, HttpPage, RequestSection};
use crate::app::{App, Layout, Msg};
use dawsha_http::agent::Approval;
use iced::widget::text_editor;
use iced::Task;
use serde_json::{json, Value};

/// The saved request of this name, when the screen is on the agent's own project.
fn saved(app: &App, ask: &Approval) -> Option<(String, String)> {
    let name = ask.request_name.as_deref()?;
    let owner = app.http.owner.as_deref()?;
    if std::path::Path::new(owner) != std::path::Path::new(&ask.project) {
        return None;
    }
    app.http.workspace.as_ref()?["collections"]
        .as_array()?
        .iter()
        .find_map(|collection| {
            let (id, _) = collection["requests"]
                .as_object()?
                .iter()
                .find(|(_, request)| request["name"].as_str() == Some(name))?;
            Some((collection["id"].as_str()?.to_owned(), id.clone()))
        })
}

/// A new request tab holding these values.
pub(super) fn open_draft(app: &mut App, request: &Value) -> Task<Msg> {
    let added = super::update(app, HttpMsg::AddRequest);
    if !app.http.request_is_new {
        return added;
    }
    let text = |key: &str| request[key].as_str().unwrap_or("").to_owned();
    app.http.request_name = text("name");
    app.http.request_method = text("method");
    app.http.request_url = text("url");
    app.http.editor = text_editor::Content::with_text(&request.to_string());
    app.http.request_is_dirty = true;
    crate::app::http_editor::split_url_query(&mut app.http);
    crate::app::http_editor::sync_path_variables(&mut app.http);
    app.http.request_tab = RequestSection::Params;
    crate::app::http_editor::select_section(&mut app.http);
    added
}

/// The agent's project when it is a folder on this computer that the screen is not on.
fn elsewhere(app: &App, ask: &Approval) -> Option<String> {
    let project = std::path::Path::new(&ask.project);
    let local = project.is_absolute() && dawsha_core::local_path::is_local(project);
    let here = app
        .http
        .owner
        .as_deref()
        .is_some_and(|owner| std::path::Path::new(owner) == project);
    (local && !here).then(|| ask.project.clone())
}

pub(in crate::app) fn edit_agent_request(app: &mut App, ask: &Approval) -> Task<Msg> {
    // The draft is filled from the screen's variables when sent, so it opens in the agent's own project.
    if let Some(folder) = elsewhere(app, ask) {
        app.http.edit_after_load = Some(ask.clone());
        let shown = crate::app::update(app, Msg::SetLayout(Layout::Http));
        let switched = super::update(app, HttpMsg::SwitchWorkspace(Some(folder)));
        return Task::batch([shown, switched]);
    }
    let found = saved(app, ask);
    let shown = crate::app::update(app, Msg::SetLayout(Layout::Http));
    app.http.page = HttpPage::Collections;
    let opened = match found {
        Some((collection, request)) => {
            super::update(app, HttpMsg::SelectRequestInCollection(collection, request))
        }
        None => {
            let body = if ask.body_preview.trim().is_empty() {
                json!({"type": "none"})
            } else {
                json!({"type": "raw", "language": "json", "text": ask.body_preview})
            };
            let name = ask.request_name.clone().unwrap_or_else(|| ask.url.clone());
            open_draft(
                app,
                &json!({"id": "draft", "name": name, "method": ask.method, "url": ask.url,
                    "params": [], "headers": [], "auth": {"type": "inherit"}, "body": body,
                    "settings": {}}),
            )
        }
    };
    app.http.notice = Some(
        if ask.url.contains('\u{2022}') || ask.body_preview.contains('\u{2022}') {
            "The agent's request was not sent. Hidden values show as dots: put them back before you send."
            .to_owned()
        } else {
            "The agent's request was not sent. Edit it here and send it yourself.".to_owned()
        },
    );
    Task::batch([shown, opened])
}
