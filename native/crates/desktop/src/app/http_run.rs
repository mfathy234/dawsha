//! Runs HTTP requests and collections away from the window event loop.

use super::http::HttpMsg;
use super::{App, Msg};
use iced::Task;
use serde_json::Value;
use std::sync::atomic::AtomicBool;
use std::sync::Arc;

/// Sends the currently edited request on a worker thread.
pub(super) fn send(app: &mut App) -> Task<Msg> {
    let request = match serde_json::from_str::<Value>(&app.http.editor.text()) {
        Ok(request) => request,
        Err(_) => {
            app.http.error = Some("The request editor must contain valid JSON.".to_owned());
            return Task::none();
        }
    };
    let cancel = Arc::new(AtomicBool::new(false));
    let signal = Arc::clone(&cancel);
    let project_dir = app.settings.folder.clone();
    app.http.sending = true;
    app.http.send_cancel = Some(cancel);
    Task::perform(
        async move {
            std::thread::spawn(move || {
                dawsha_http::send_http_cancellable(
                    &request,
                    1_000_000,
                    project_dir.as_deref(),
                    Some(&signal),
                )
            })
            .join()
            .unwrap_or_else(|_| Err("The request worker stopped unexpectedly.".to_owned()))
        },
        |result| Msg::Http(HttpMsg::Sent(result)),
    )
}

/// Runs the selected collection on a worker thread.
pub(super) fn run_collection(app: &mut App) -> Task<Msg> {
    let (Some(workspace), Some(id)) = (
        app.http.workspace.as_ref(),
        app.http.collection_id.as_deref(),
    ) else {
        return Task::none();
    };
    let Some(collection) = workspace
        .get("collections")
        .and_then(Value::as_array)
        .and_then(|items| {
            items
                .iter()
                .find(|item| item.get("id").and_then(Value::as_str) == Some(id))
        })
        .cloned()
    else {
        return Task::none();
    };
    let project_dir = app.settings.folder.clone();
    let cancel = Arc::new(AtomicBool::new(false));
    let signal = Arc::clone(&cancel);
    app.http.running = true;
    app.http.run_cancel = Some(cancel);
    let options = dawsha_http::RunnerOptions {
        iterations: 1,
        delay_ms: 0,
        stop_on_failure: false,
        data_file: None,
    };
    app.http.progress = Some(dawsha_http::RunProgress {
        completed: 0,
        total: collection
            .get("requests")
            .and_then(Value::as_object)
            .map_or(0, serde_json::Map::len),
        steps: Vec::new(),
        done: false,
    });
    Task::perform(
        async move {
            std::thread::spawn(move || {
                dawsha_http::run_collection_controlled(
                    dawsha_http::RunContext {
                        collection: &collection,
                        folder_id: None,
                        request_ids: None,
                        options: &options,
                        body_cap_bytes: 1_000_000,
                        project_dir: project_dir.as_deref(),
                        cancelled: &signal,
                    },
                    |_| {},
                )
            })
            .join()
            .unwrap_or_else(|_| Err("The collection runner stopped unexpectedly.".to_owned()))
        },
        |result| Msg::Http(HttpMsg::RunFinished(result)),
    )
}
