//! Makes, renames and deletes folders, and renames collections.

use super::http_collections::fresh_id;
use super::http_persistence::{persist_tabs, save_workspace};
use super::*;

/// One action on a folder or collection name.
#[derive(Debug, Clone)]
pub enum FolderMsg {
    /// Makes a folder in a collection, under a parent folder when given, and asks its name.
    New(String, Option<String>),
    /// Asks for a new name of a folder, or of the collection when no folder is given.
    Rename(String, Option<String>),
    /// Types in the name dialog.
    Name(String),
    /// Keeps the typed name.
    Apply,
    /// Closes the name dialog.
    Cancel,
    /// Asks before deleting a folder and what is in it.
    AskDelete(String, String),
    /// Keeps the folder.
    CancelDelete,
    /// Deletes the folder.
    ConfirmDelete,
}

/// The name being typed for a folder or collection.
#[derive(Debug, Clone)]
pub struct Naming {
    /// Collection of the item.
    pub collection: String,
    /// The folder, or the collection itself when absent.
    pub folder: Option<String>,
    /// Typed name.
    pub name: String,
    /// The request being named, instead of a folder or collection.
    pub request: Option<String>,
}

/// A folder waiting for the delete answer.
#[derive(Debug, Clone)]
pub struct FolderDelete {
    /// Collection of the folder.
    pub collection: String,
    /// The folder.
    pub folder: String,
    /// Its name, shown in the question.
    pub name: String,
    /// Ids of everything that goes with it.
    pub items: Vec<String>,
}

fn collection_mut<'a>(state: &'a mut HttpState, id: &str) -> Option<&'a mut Value> {
    state.workspace.as_mut()?["collections"]
        .as_array_mut()?
        .iter_mut()
        .find(|item| item["id"] == id)
}

fn name_of(state: &HttpState, collection: &str, folder: Option<&str>) -> String {
    let found = state
        .workspace
        .as_ref()
        .and_then(|workspace| workspace["collections"].as_array())
        .and_then(|items| items.iter().find(|item| item["id"] == collection));
    let item = match folder {
        Some(folder) => found.map(|item| &item["folders"][folder]),
        None => found,
    };
    item.and_then(|item| item["name"].as_str())
        .unwrap_or("Folder")
        .to_owned()
}

/// Applies one folder action.
pub(super) fn update(app: &mut crate::app::App, message: FolderMsg) -> Task<crate::app::Msg> {
    match message {
        FolderMsg::New(collection_id, parent) => {
            app.http.request_menu = None;
            let id = fresh_id("folder");
            let Some(collection) = collection_mut(&mut app.http, &collection_id) else {
                return Task::none();
            };
            if !collection["folders"].is_object() {
                collection["folders"] = json!({});
            }
            if !collection["order"].is_array() {
                collection["order"] = json!([]);
            }
            let folder = json!({
                "id": id, "name": "New folder", "auth": {"type": "inherit"}, "order": [],
            });
            if let Err(error) = dawsha_http::save_folder(collection, parent.as_deref(), folder) {
                app.http.error = Some(error);
                return Task::none();
            }
            app.http.naming = Some(Naming {
                collection: collection_id,
                folder: Some(id),
                name: "New folder".to_owned(),
                request: None,
            });
            save_workspace(app)
        }
        FolderMsg::Rename(collection, folder) => {
            app.http.request_menu = None;
            let name = name_of(&app.http, &collection, folder.as_deref());
            app.http.naming = Some(Naming {
                collection,
                folder,
                name,
                request: None,
            });
            Task::none()
        }
        FolderMsg::Name(name) => {
            if let Some(naming) = &mut app.http.naming {
                naming.name = name;
            }
            Task::none()
        }
        FolderMsg::Cancel => {
            app.http.naming = None;
            Task::none()
        }
        FolderMsg::Apply => {
            let Some(naming) = app.http.naming.take() else {
                return Task::none();
            };
            let name = naming.name.trim().to_owned();
            if let Some(id) = naming.request.as_deref().filter(|_| !name.is_empty()) {
                return super::tree_ops::apply_request_name(app, &naming.collection, id, &name);
            }
            let Some(collection) = collection_mut(&mut app.http, &naming.collection) else {
                return Task::none();
            };
            if name.is_empty() {
                return Task::none();
            }
            match &naming.folder {
                Some(folder) => collection["folders"][folder.as_str()]["name"] = name.into(),
                None => collection["name"] = name.into(),
            }
            save_workspace(app)
        }
        FolderMsg::AskDelete(collection, folder) => {
            app.http.request_menu = None;
            let Some(workspace) = app.http.workspace.as_ref() else {
                return Task::none();
            };
            match dawsha_http::delete_folder_preview(workspace, &collection, &folder) {
                Ok(items) => {
                    let name = name_of(&app.http, &collection, Some(&folder));
                    app.http.delete_folder = Some(FolderDelete {
                        collection,
                        folder,
                        name,
                        items,
                    });
                }
                Err(error) => app.http.error = Some(error),
            }
            Task::none()
        }
        FolderMsg::CancelDelete => {
            app.http.delete_folder = None;
            Task::none()
        }
        FolderMsg::ConfirmDelete => {
            let Some(doomed) = app.http.delete_folder.take() else {
                return Task::none();
            };
            let before = app.http.workspace.clone().map(Box::new);
            let Some(collection) = collection_mut(&mut app.http, &doomed.collection) else {
                return Task::none();
            };
            if let Err(error) = dawsha_http::delete_folder(collection, &doomed.folder) {
                app.http.error = Some(error);
                return Task::none();
            }
            let socket = if app
                .http
                .ws_owner
                .as_ref()
                .is_some_and(|owner| doomed.items.contains(owner))
            {
                super::http_websocket::drop_socket(app)
            } else {
                Task::none()
            };
            app.http
                .request_tabs
                .retain(|id, _| !doomed.items.contains(id));
            app.http
                .open_requests
                .retain(|id| !doomed.items.contains(id));
            if app
                .http
                .request_tab_id
                .as_ref()
                .is_some_and(|id| doomed.items.contains(id))
            {
                app.http.request_tab_id = None;
                app.http.request_id = None;
                app.http.request_is_dirty = false;
                match app.http.open_requests.last().cloned() {
                    Some(next) => crate::app::http_editor::select_request(&mut app.http, &next),
                    None => crate::app::http_editor::select_first_request(&mut app.http),
                }
            }
            app.http.delete_undo = before;
            Task::batch([socket, save_workspace(app), persist_tabs(app)])
        }
    }
}
