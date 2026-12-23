//! Runs HTTP requests and collections away from the window event loop.

use super::http::HttpMsg;
use super::{App, Msg};
use iced::Task;
use serde_json::Value;
use std::sync::atomic::AtomicBool;
use std::sync::Arc;

/// Sends the currently edited request on a worker thread.
pub(super) fn send(app: &mut App) -> Task<Msg> {
    // Enter in the address and the Ctrl+Enter shortcut can both ask for the same send.
    if app.http.sending {
        return Task::none();
    }
    let request = match super::http_editor::edited_request(&app.http) {
        Ok(request) => request,
        Err(error) => {
            app.http.error = Some(error);
            return Task::none();
        }
    };
    if request
        .get("url")
        .and_then(Value::as_str)
        .is_none_or(|url| url.trim().is_empty())
    {
        app.http.error = Some("Enter a URL before sending the request.".to_owned());
        return Task::none();
    }
    let cancel = Arc::new(AtomicBool::new(false));
    let signal = Arc::clone(&cancel);
    let project_dir = app.settings.folder.clone();
    let workspace = app.http.workspace.clone().unwrap_or(Value::Null);
    let mut cookies = jar(&app.http);
    let collection_id = app.http.collection_id.clone();
    let environment_id = active_environment(&workspace);
    app.http.send_seq = app.http.send_seq.wrapping_add(1);
    let seq = app.http.send_seq;
    app.http.sent_request_id = request
        .get("id")
        .and_then(Value::as_str)
        .map(str::to_owned)
        .or_else(|| app.http.request_id.clone());
    app.http.sent_tab_id = app.http.request_tab_id.clone();
    app.http.sent_collection_id = collection_id.clone();
    app.http.sent_secrets = dawsha_http::request_secrets(&request);
    app.http.sent_request = Some(dawsha_http::mask_secrets(&request, &app.http.sent_secrets));
    app.http.sending = true;
    app.http.send_cancel = Some(cancel);
    Task::perform(
        async move {
            std::thread::spawn(move || {
                let mut after = workspace.clone();
                let done = dawsha_http::run_exchange(
                    &dawsha_http::Exchange {
                        request: &request,
                        collection_id: collection_id.as_deref(),
                        environment_id: environment_id.as_deref(),
                        variables: &Default::default(),
                        scripts: true,
                        body_cap_bytes: BODY_CAP,
                        project_dir: project_dir.as_deref(),
                        cancelled: Some(&signal),
                    },
                    &mut after,
                    &mut cookies,
                );
                Box::new(super::http::SendDone {
                    seq,
                    response: done.response,
                    request: done.request,
                    secrets: done.secrets,
                    effects: super::http::Effects {
                        before: workspace,
                        after,
                        collection_id,
                        environment_id,
                    },
                    cookies: cookies.iter().map(cookie_value).collect(),
                })
            })
            .join()
            .ok()
        },
        move |done| {
            Msg::Http(done.map_or_else(
                || HttpMsg::Sent(Err("The request worker stopped unexpectedly.".to_owned())),
                HttpMsg::Exchanged,
            ))
        },
    )
}

pub(super) const BODY_CAP: usize = 1_000_000;

/// The id of the environment the screen has chosen.
pub(super) fn active_environment(workspace: &Value) -> Option<String> {
    workspace["activeEnvironmentId"].as_str().map(str::to_owned)
}

/// The cookie jar as the transport reads it.
pub(super) fn jar(state: &super::http::HttpState) -> Vec<dawsha_http::Cookie> {
    state
        .cookies
        .iter()
        .filter_map(super::http::cookie_from_value)
        .collect()
}

pub(super) fn cookie_value(cookie: &dawsha_http::Cookie) -> Value {
    serde_json::json!({
        "name": cookie.name,
        "value": cookie.value,
        "domain": cookie.domain,
        "path": cookie.path,
        "expires": cookie.expires,
        "httpOnly": cookie.http_only,
        "secure": cookie.secure,
    })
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
    let available = match dawsha_http::ordered_requests(&collection, None) {
        Ok(ids) => ids,
        Err(error) => {
            app.http.error = Some(error);
            return Task::none();
        }
    };
    let order = if app.http.runner_order.is_empty() {
        available.clone()
    } else {
        app.http.runner_order.clone()
    };
    let request_ids = order
        .into_iter()
        .filter(|request_id| {
            available.iter().any(|candidate| candidate == request_id)
                && !app.http.runner_skipped.contains(request_id)
        })
        .collect::<Vec<_>>();
    if request_ids.is_empty() {
        app.http.error = Some("Select at least one request to run.".to_owned());
        return Task::none();
    }
    let project_dir = app.settings.folder.clone();
    let mut workspace = app.http.workspace.clone().unwrap_or(Value::Null);
    let mut cookies = jar(&app.http);
    let environment_id = active_environment(&workspace);
    let cancel = Arc::new(AtomicBool::new(false));
    let signal = Arc::clone(&cancel);
    app.http.running = true;
    app.http.run_cancel = Some(cancel);
    let options = dawsha_http::RunnerOptions {
        iterations: app.http.runner_iterations.unwrap_or(1),
        delay_ms: app.http.runner_delay_ms,
        stop_on_failure: app.http.runner_stop_on_failure,
        data_file: app.http.runner_data_file.clone().map(Into::into),
    };
    app.http.progress = Some(dawsha_http::RunProgress {
        completed: 0,
        total: request_ids.len().saturating_mul(options.iterations),
        steps: Vec::new(),
        done: false,
    });
    Task::perform(
        async move {
            std::thread::spawn(move || {
                let collection_id = collection["id"].as_str().map(str::to_owned);
                dawsha_http::run_collection_with(
                    dawsha_http::RunContext {
                        collection: &collection,
                        folder_id: None,
                        request_ids: Some(&request_ids),
                        options: &options,
                        body_cap_bytes: BODY_CAP,
                        project_dir: project_dir.as_deref(),
                        cancelled: &signal,
                    },
                    |request, row| {
                        dawsha_http::run_exchange(
                            &dawsha_http::Exchange {
                                request,
                                collection_id: collection_id.as_deref(),
                                environment_id: environment_id.as_deref(),
                                variables: row,
                                scripts: true,
                                body_cap_bytes: BODY_CAP,
                                project_dir: project_dir.as_deref(),
                                cancelled: Some(&signal),
                            },
                            &mut workspace,
                            &mut cookies,
                        )
                        .response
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

/// Moves one request in the runner's explicit order.
pub(super) fn move_runner_request(
    state: &mut super::http::HttpState,
    id: &str,
    up: bool,
) -> Result<(), String> {
    let Some(collection) = state
        .workspace
        .as_ref()
        .and_then(|workspace| workspace.get("collections"))
        .and_then(Value::as_array)
        .and_then(|collections| {
            collections.iter().find(|collection| {
                collection.get("id").and_then(Value::as_str) == state.collection_id.as_deref()
            })
        })
    else {
        return Err("Select a collection before changing the run order.".to_owned());
    };
    if state.runner_order.is_empty() {
        state.runner_order = dawsha_http::ordered_requests(collection, None)?;
    }
    let Some(index) = state.runner_order.iter().position(|item| item == id) else {
        return Err("The request is not in the runner order.".to_owned());
    };
    let destination = if up {
        index.checked_sub(1)
    } else if index + 1 < state.runner_order.len() {
        Some(index + 1)
    } else {
        None
    };
    if let Some(destination) = destination {
        state.runner_order.swap(index, destination);
    }
    Ok(())
}
