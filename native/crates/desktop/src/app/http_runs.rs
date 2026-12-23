//! The collection runner: running with progress, keeping each run and opening old ones.

use super::http_collections::fresh_id;
use super::http_persistence::paths;
use super::http_update_runtime::{kept_response, KEPT_RESPONSES};
use super::run_records::{export, keep, list_runs, progress_json, progress_of};
use super::{HttpMenu, HttpMsg, TrustAsk};
use crate::app::http_run::{active_environment, cookie_value, jar};
use crate::app::{App, Msg};
use dawsha_http::ScriptTrust;
use iced::futures::channel::mpsc::unbounded;
use iced::Task;
use serde_json::{json, Value};
use std::cell::RefCell;
use std::collections::{BTreeSet, VecDeque};
use std::sync::atomic::AtomicBool;
use std::sync::Arc;

fn by_id<'a>(list: &'a Value, id: Option<&str>) -> Option<&'a Value> {
    list.as_array()?
        .iter()
        .find(|item| item["id"].as_str() == id)
}

/// The collection and folder the runner is on: the chosen ones, else the selected collection.
pub(crate) fn runner_scope(state: &super::HttpState) -> Option<(&Value, Option<&str>)> {
    let collections = state.workspace.as_ref()?["collections"].as_array()?;
    let find = |id: Option<&str>| collections.iter().find(|item| item["id"].as_str() == id);
    let collection = find(state.runner_collection.as_deref())
        .or_else(|| find(state.collection_id.as_deref()))
        .or_else(|| collections.first())?;
    let folder = state
        .runner_folder
        .as_deref()
        .filter(|id| collection["folders"].get(id).is_some());
    Some((collection, folder))
}

/// Runs the runner's collection on a worker thread.
pub(super) fn run_collection(app: &mut App) -> Task<Msg> {
    run_trusting(app, false)
}

/// Runs, asking first when a request's scripts are not trusted; `skip` runs without them.
pub(super) fn run_trusting(app: &mut App, skip: bool) -> Task<Msg> {
    if app.http.running {
        return Task::none();
    }
    let Some((collection, folder_id)) = runner_scope(&app.http) else {
        return Task::none();
    };
    let (collection, folder_id) = (collection.clone(), folder_id.map(str::to_owned));
    let available = match dawsha_http::ordered_requests(&collection, folder_id.as_deref()) {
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
        app.http.error = Some("Tick at least one request to run.".to_owned());
        return Task::none();
    }
    let project_dir = app.http.owner.clone();
    let mut workspace = app.http.workspace.clone().unwrap_or(Value::Null);
    if !skip {
        let question = request_ids.iter().find_map(|request_id| {
            let request = &collection["requests"][request_id.as_str()];
            match dawsha_http::script_trust(&workspace, collection["id"].as_str(), request) {
                ScriptTrust::Ask { entry, name } => Some(TrustAsk {
                    entry,
                    name,
                    run: true,
                }),
                _ => None,
            }
        });
        if question.is_some() {
            app.http.trust_ask = question;
            return Task::none();
        }
    }
    let mut cookies = jar(&app.http);
    let environment_id = active_environment(&workspace);
    let cancel = Arc::new(AtomicBool::new(false));
    let signal = Arc::clone(&cancel);
    let body_cap = app.settings.http.body_cap;
    let history_limit = app.settings.http.history_limit;
    let options = dawsha_http::RunnerOptions {
        iterations: app.http.runner_iterations.unwrap_or(1),
        delay_ms: app.http.runner_delay_ms,
        stop_on_failure: app.http.runner_stop_on_failure,
        data_file: app.http.runner_data_file.clone().map(Into::into),
    };
    let run_id = fresh_id("run");
    let environment_name = by_id(&workspace["environments"], environment_id.as_deref())
        .map_or(Value::Null, |environment| environment["name"].clone());
    let record = json!({"runId":run_id,"at":crate::services_ui::now_millis(),
        "collectionId":collection["id"],"collectionName":collection["name"],
        "folderName":folder_id.as_deref()
            .map_or(Value::Null, |id| collection["folders"][id]["name"].clone()),"environmentName":environment_name,"caller":{"kind":"user"},
        "iterations":options.iterations});
    app.http.running = true;
    app.http.run_cancel = Some(cancel);
    app.http.run_id = Some(run_id.clone());
    app.http.viewing = None;
    app.http.progress = Some(dawsha_http::RunProgress {
        completed: 0,
        total: request_ids.len().saturating_mul(options.iterations),
        steps: Vec::new(),
        passed: 0,
        failed: 0,
        done: false,
    });
    let (save_responses, keep_variables) = (
        !app.http.runner_skip_responses,
        app.http.runner_keep_variables,
    );
    let (_, machine, secrets_dir) = paths(app);
    let (events, received) = unbounded();
    let spawned = std::thread::Builder::new()
        .name("http-runner".to_owned())
        .spawn(move || {
            let collection_id = collection["id"].as_str().map(str::to_owned);
            // Newest first, as the history shows them.
            let entries = RefCell::new(VecDeque::new());
            let secrets = RefCell::new(BTreeSet::new());
            let result = dawsha_http::run_collection_with(
                dawsha_http::RunContext {
                    collection: &collection,
                    folder_id: folder_id.as_deref(),
                    request_ids: Some(&request_ids),
                    options: &options,
                    body_cap_bytes: body_cap,
                    project_dir: project_dir.as_deref(),
                    cancelled: &signal,
                },
                |request, row| {
                    let scripts =
                        dawsha_http::script_trust(&workspace, collection_id.as_deref(), request)
                            == ScriptTrust::Run;
                    let mut found = dawsha_http::send_secrets(
                        request,
                        &workspace,
                        collection_id.as_deref(),
                        environment_id.as_deref(),
                    );
                    let before = keep_variables.then(|| workspace.clone());
                    let done = dawsha_http::run_exchange(
                        &dawsha_http::Exchange {
                            request,
                            collection_id: collection_id.as_deref(),
                            environment_id: environment_id.as_deref(),
                            variables: row,
                            scripts,
                            body_cap_bytes: body_cap,
                            project_dir: project_dir.as_deref(),
                            cancelled: Some(&signal),
                        },
                        &mut workspace,
                        &mut cookies,
                    );
                    if let Some(before) = before.filter(|before| *before != workspace) {
                        let effects = super::Effects {
                            owner: project_dir.clone(),
                            before,
                            after: workspace.clone(),
                            collection_id: collection_id.clone(),
                            environment_id: environment_id.clone(),
                        };
                        let _ = events.unbounded_send(HttpMsg::RunEffects(Box::new(effects)));
                    }
                    found.extend(done.secrets);
                    let mut entry = entry(
                        &done.request,
                        &done.response,
                        &found,
                        collection_id.as_deref(),
                        &run_id,
                    );
                    if !save_responses {
                        if let Some(entry) = entry.as_object_mut() {
                            entry.remove("response");
                        }
                    }
                    secrets.borrow_mut().extend(found);
                    let mut kept = entries.borrow_mut();
                    kept.push_front(entry.clone());
                    kept.truncate(history_limit);
                    if let Some(old) = kept.get_mut(KEPT_RESPONSES) {
                        if let Some(old) = old.as_object_mut() {
                            old.remove("response");
                        }
                    }
                    let _ = events.unbounded_send(HttpMsg::RunStepDone(run_id.clone(), entry));
                    done.response
                },
                |mut progress| {
                    // A run is shown and can be exported while it goes, so its secrets are hidden here too.
                    let known: Vec<String> = secrets.borrow().iter().cloned().collect();
                    for step in &mut progress.steps {
                        step.name = dawsha_http::mask_text(&step.name, &known);
                        if let Some(error) = &mut step.error {
                            *error = dawsha_http::mask_text(error, &known);
                        }
                        for test in &mut step.tests {
                            *test = dawsha_http::mask_secrets(test, &known);
                        }
                    }
                    let _ = events.unbounded_send(HttpMsg::RunProgress(run_id.clone(), progress));
                },
            );
            let entries: Vec<Value> = entries.into_inner().into();
            let secrets: Vec<String> = secrets.into_inner().into_iter().collect();
            let result = result.and_then(|steps| {
                let mut record = record;
                record["progress"] = progress_json(&run_id, &steps, &entries);
                let record = dawsha_http::mask_secrets(&record, &secrets);
                // Shown and exported from the masked copy.
                let shown = progress_of(&record).steps;
                let jar: Vec<Value> = cookies.iter().map(cookie_value).collect();
                keep(&machine, secrets_dir, record, &entries, &jar, history_limit)?;
                let _ = events.unbounded_send(HttpMsg::RunKept(project_dir.clone(), entries, jar));
                Ok(shown)
            });
            let _ = events.unbounded_send(HttpMsg::RunFinished(run_id.clone(), result));
        });
    if spawned.is_err() {
        app.http.running = false;
        app.http.run_id = None;
        app.http.error = Some("The collection runner could not start.".to_owned());
        return Task::none();
    }
    Task::run(received, Msg::Http)
}

/// One history entry of a run's step, masked.
fn entry(
    request: &Value,
    response: &Result<Value, String>,
    secrets: &[String],
    collection_id: Option<&str>,
    run_id: &str,
) -> Value {
    let response = match response {
        Ok(response) => response.clone(),
        Err(error) => json!({"error": error}),
    };
    let url = response["sent"]["url"]
        .as_str()
        .or_else(|| request["url"].as_str())
        .unwrap_or("");
    let mut entry = json!({
        "id": fresh_id("history"),
        "at": crate::services_ui::now_millis(),
        "method": request["method"].as_str().unwrap_or("GET"),
        "url": dawsha_http::mask_text(url, secrets),
        "status": response["status"],
        "totalMs": response["timing"]["totalMs"],
        "bodyBytes": response["bodyBytes"],
        "caller": {"kind":"user"},
        "paneId": Value::Null,
        "requestId": request["id"],
        "collectionId": collection_id,
        "runId": run_id
    });
    entry["response"] = kept_response(&dawsha_http::mask_secrets(&response, secrets));
    entry
}

pub(super) fn update(app: &mut App, message: HttpMsg) -> Task<Msg> {
    let current = |app: &App, id: &str| app.http.run_id.as_deref() == Some(id);
    match message {
        HttpMsg::RunProgress(id, progress) if current(app, &id) => {
            app.http.progress = Some(progress);
        }
        HttpMsg::RunProgress(id, progress) => app.http.parked.progress(&id, progress),
        HttpMsg::RunFinished(id, result) if !current(app, &id) => {
            if let (Some(owner), Err(error)) = (app.http.parked.finished(&id), result) {
                app.status = format!("The run in the project you left failed: {error}");
                app.http.parked.keep_error(owner, error);
            }
        }
        HttpMsg::RunStepDone(id, entry) if current(app, &id) => {
            app.http.history.insert(0, entry);
            if let Some(old) = app.http.history.get_mut(KEPT_RESPONSES) {
                if let Some(old) = old.as_object_mut() {
                    old.remove("response");
                }
            }
            app.http.history.truncate(app.settings.http.history_limit);
        }
        HttpMsg::RunFinished(id, result) if current(app, &id) => {
            app.http.running = false;
            app.http.run_cancel = None;
            match result {
                Ok(steps) => {
                    if let Some(progress) = app.http.progress.as_mut() {
                        progress.steps = steps;
                        progress.done = true;
                    }
                }
                Err(error) => {
                    app.http.progress = None;
                    app.http.error = Some(error);
                }
            }
        }
        HttpMsg::ListRuns => return list_runs(app),
        HttpMsg::RunsListed(owner, result) if owner == app.http.owner => match result {
            Ok(runs) if runs.is_empty() => {
                app.http.notice = Some("No past runs yet. Finished runs are kept here.".to_owned());
            }
            Ok(runs) => {
                app.http.runs = runs;
                app.http.menu = Some(HttpMenu::PastRuns);
            }
            Err(error) => app.http.error = Some(error),
        },
        HttpMsg::OpenRun(id) => {
            app.http.menu = None;
            if app.http.running {
                app.http.notice = Some("Stop the run to look at a past one.".to_owned());
            } else if let Some(run) = app.http.runs.iter().find(|run| run["runId"] == id.as_str()) {
                app.http.progress = Some(progress_of(run));
                app.http.viewing = Some(run.clone());
            }
        }
        HttpMsg::CloseRun => {
            app.http.viewing = None;
            app.http.progress = None;
        }
        HttpMsg::ExportRun => return export(app),
        _ => {}
    }
    Task::none()
}

/// Moves one request in the runner's explicit order.
pub(super) fn move_runner_request(
    state: &mut super::HttpState,
    id: &str,
    up: bool,
) -> Result<(), String> {
    let Some((collection, folder)) = runner_scope(state) else {
        return Err("Select a collection before changing the run order.".to_owned());
    };
    if state.runner_order.is_empty() {
        state.runner_order = dawsha_http::ordered_requests(collection, folder)?;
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
