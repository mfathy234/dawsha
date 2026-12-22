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
    let environment = environment_values(&app.http);
    app.http.sent_request = Some(request.clone());
    app.http.sent_request_id = request
        .get("id")
        .and_then(Value::as_str)
        .map(str::to_owned)
        .or_else(|| app.http.request_id.clone());
    app.http.sent_tab_id = app.http.request_tab_id.clone();
    app.http.sent_collection_id = app.http.collection_id.clone();
    let collection = app
        .http
        .workspace
        .as_ref()
        .and_then(|workspace| workspace.get("collections"))
        .and_then(Value::as_array)
        .and_then(|items| {
            items.iter().find(|item| {
                item.get("id").and_then(Value::as_str) == app.http.collection_id.as_deref()
            })
        })
        .map(|item| variable_values(item.get("variables")))
        .unwrap_or_default();
    let globals = app
        .http
        .workspace
        .as_ref()
        .map(|workspace| variable_values(workspace.get("globals")))
        .unwrap_or_default();
    app.http.sent_secrets = environment
        .values()
        .chain(collection.values())
        .chain(globals.values())
        .filter(|secret| secret.chars().count() >= 6)
        .cloned()
        .collect();
    app.http.sending = true;
    app.http.send_cancel = Some(cancel);
    Task::perform(
        async move {
            std::thread::spawn(move || {
                let mut request = request;
                let pre = request
                    .get("scripts")
                    .and_then(|scripts| scripts.get("preRequest"))
                    .and_then(Value::as_str)
                    .unwrap_or("")
                    .to_owned();
                let post = request
                    .get("scripts")
                    .and_then(|scripts| scripts.get("postResponse"))
                    .and_then(Value::as_str)
                    .unwrap_or("")
                    .to_owned();
                let mut variables = std::collections::BTreeMap::new();
                let mut tests = Vec::new();
                let mut logs = Vec::new();
                if !pre.trim().is_empty() {
                    let output = dawsha_http::run_script(
                        &pre,
                        dawsha_http::ScriptInput {
                            request: request.clone(),
                            response: None,
                            phase: "pre".to_owned(),
                            variables,
                            iteration_data: std::collections::BTreeMap::new(),
                            environment: environment.clone(),
                            collection: collection.clone(),
                            globals: globals.clone(),
                        },
                        &mut |nested: Value| {
                            dawsha_http::send_http_cancellable(
                                &nested,
                                1_000_000,
                                project_dir.as_deref(),
                                Some(&signal),
                            )
                        },
                    )?;
                    request = output.request;
                    variables = output.variables;
                    tests.extend(output.tests);
                    logs.extend(output.logs);
                }
                let mut response = dawsha_http::send_http_cancellable(
                    &request,
                    1_000_000,
                    project_dir.as_deref(),
                    Some(&signal),
                )?;
                if !post.trim().is_empty() {
                    let output = dawsha_http::run_script(
                        &post,
                        dawsha_http::ScriptInput {
                            request,
                            response: Some(response.clone()),
                            phase: "post".to_owned(),
                            variables,
                            iteration_data: std::collections::BTreeMap::new(),
                            environment,
                            collection,
                            globals,
                        },
                        &mut |nested: Value| {
                            dawsha_http::send_http_cancellable(
                                &nested,
                                1_000_000,
                                project_dir.as_deref(),
                                Some(&signal),
                            )
                        },
                    )?;
                    tests.extend(output.tests);
                    logs.extend(output.logs);
                }
                if let Some(object) = response.as_object_mut() {
                    object.insert("tests".into(), Value::Array(tests));
                    object.insert("logs".into(), Value::Array(logs));
                }
                Ok(response)
            })
            .join()
            .unwrap_or_else(|_| Err("The request worker stopped unexpectedly.".to_owned()))
        },
        |result| Msg::Http(HttpMsg::Sent(result)),
    )
}

fn variable_values(value: Option<&Value>) -> std::collections::BTreeMap<String, String> {
    value
        .and_then(Value::as_array)
        .into_iter()
        .flatten()
        .filter(|item| item.get("enabled").and_then(Value::as_bool) != Some(false))
        .filter_map(|item| {
            Some((
                item.get("key")?.as_str()?.to_owned(),
                item.get("currentValue")
                    .or_else(|| item.get("sharedValue"))
                    .or_else(|| item.get("value"))?
                    .as_str()?
                    .to_owned(),
            ))
        })
        .collect()
}

fn environment_values(
    state: &super::http::HttpState,
) -> std::collections::BTreeMap<String, String> {
    let Some(workspace) = state.workspace.as_ref() else {
        return Default::default();
    };
    let active = workspace.get("activeEnvironmentId").and_then(Value::as_str);
    workspace
        .get("environments")
        .and_then(Value::as_array)
        .and_then(|items| {
            items
                .iter()
                .find(|item| item.get("id").and_then(Value::as_str) == active)
        })
        .map(|item| variable_values(item.get("variables")))
        .unwrap_or_default()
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
                dawsha_http::run_collection_controlled(
                    dawsha_http::RunContext {
                        collection: &collection,
                        folder_id: None,
                        request_ids: Some(&request_ids),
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
