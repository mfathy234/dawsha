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
    let environment = environment_values(&app.http);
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
