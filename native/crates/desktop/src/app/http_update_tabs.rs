//! Handles request tabs, discard prompts and workspace switching.

use super::*;

/// Applies a request-tab or workspace-switch action.
pub(super) fn update_tabs(app: &mut crate::app::App, message: HttpMsg) -> Task<crate::app::Msg> {
    match message {
        HttpMsg::SwitchWorkspace(folder) => {
            if has_unsaved_request(&app.http) {
                app.http.discard_confirmation = Some(HttpDiscardAction::SwitchWorkspace(folder));
                return Task::none();
            }
            Task::batch([persist_tabs(app), switch_workspace(app, folder)])
        }
        HttpMsg::ActivateRequest(id) => {
            crate::app::http_editor::store_active_tab(&mut app.http);
            if let Some(tab) = app.http.request_tabs.get(&id) {
                app.http.collection_id = Some(tab.collection_id.clone());
                crate::app::http_editor::select_request(&mut app.http, &id);
                return persist_tabs(app);
            }
            if app.http.workspace.as_ref().is_some_and(|workspace| {
                workspace
                    .get("collections")
                    .and_then(Value::as_array)
                    .is_some_and(|collections| {
                        collections.iter().any(|collection| {
                            collection.get("id").and_then(Value::as_str)
                                == app.http.collection_id.as_deref()
                                && collection
                                    .get("requests")
                                    .and_then(|requests| requests.get(&id))
                                    .is_some()
                        })
                    })
            }) {
                crate::app::http_editor::select_request(&mut app.http, &id);
            }
            persist_tabs(app)
        }
        HttpMsg::CloseRequest(id) => {
            let dirty = if app.http.request_tab_id.as_deref() == Some(&id) {
                app.http.request_is_dirty
            } else {
                app.http.request_tabs.get(&id).is_some_and(|tab| tab.dirty)
            };
            if dirty {
                app.http.discard_confirmation = Some(HttpDiscardAction::Close(id));
                return Task::none();
            }
            close_request(app, &id);
            persist_tabs(app)
        }
        HttpMsg::ConfirmDiscard => {
            let Some(action) = app.http.discard_confirmation.take() else {
                return Task::none();
            };
            match action {
                HttpDiscardAction::Close(id) => {
                    close_request(app, &id);
                    persist_tabs(app)
                }
                HttpDiscardAction::SwitchWorkspace(folder) => switch_workspace(app, folder),
            }
        }
        HttpMsg::CancelDiscard => {
            app.http.discard_confirmation = None;
            Task::none()
        }
        _ => Task::none(),
    }
}
