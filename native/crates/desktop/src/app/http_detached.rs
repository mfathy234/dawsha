//! What a send or a run leaves behind after the window moved to another project: it is written to the files of the
//! project it was made in.

use super::http_persistence::{machine_state_lock, persist_cookies};
use super::http_update_runtime::{apply_effects, history_entry, remember, KEPT_RESPONSES};
use super::{Effects, HttpMsg, SendDone};
use crate::app::{App, Msg};
use crate::secrets::WindowsSecretStore;
use iced::Task;
use serde_json::{json, Value};

/// Keeps a variable change, in the open workspace when it is still the one that made it.
pub(super) fn keep_effects(app: &mut App, effects: Effects) -> Task<Msg> {
    if effects.owner == app.http.owner && app.http.workspace.is_some() {
        return apply_effects(app, &effects);
    }
    write(app, effects, None, None)
}

/// The end of a send whose project is no longer on the screen.
pub(super) fn finish_send(app: &mut App, done: SendDone) -> Task<Msg> {
    let response = done
        .response
        .unwrap_or_else(|error| json!({"error": error}));
    let entry = history_entry(
        &response,
        &done.request,
        &done.secrets,
        (
            done.request["id"].as_str().map(str::to_owned),
            done.effects.collection_id.clone(),
        ),
        None,
    );
    keep_send(app, done.effects, entry, done.cookies)
}

/// Keeps what a send left behind with the project it was made in, on screen or not.
pub(super) fn keep_send(
    app: &mut App,
    effects: Effects,
    entry: Value,
    cookies: Vec<Value>,
) -> Task<Msg> {
    if effects.owner == app.http.owner && app.http.workspace.is_some() {
        let saved = apply_effects(app, &effects);
        app.http.cookies = cookies;
        return Task::batch([saved, persist_cookies(app), remember(app, entry)]);
    }
    write(app, effects, Some(entry), Some(cookies))
}

fn write(
    app: &App,
    effects: Effects,
    entry: Option<Value>,
    cookies: Option<Vec<Value>>,
) -> Task<Msg> {
    let data = dawsha_supervisor::paths::data_dir();
    let limit = app.settings.http.history_limit;
    let asked = effects.owner.clone();
    crate::work::perform(
        async move {
            std::thread::spawn(move || {
                let owner = effects.owner.as_deref();
                let root = dawsha_http::workspace_root(owner);
                let machine = dawsha_http::machine_file(&data, owner);
                let store = WindowsSecretStore::new(data.join("secrets"));
                let scoped = dawsha_http::WorkspaceSecrets::new(&store, owner);
                let _machine_lock = machine_state_lock()?;
                let mut workspace =
                    dawsha_http::load_workspace_with_secrets(&root, &machine, &store, &scoped)?;
                if dawsha_http::merge_script_scopes(
                    &mut workspace,
                    &effects.before,
                    &effects.after,
                    effects.collection_id.as_deref(),
                    effects.environment_id.as_deref(),
                ) {
                    dawsha_http::save_workspace_with_secrets(
                        &root, &workspace, &machine, &store, &scoped,
                    )?;
                }
                let Some(mut entry) = entry else {
                    return Ok(());
                };
                let mut state = dawsha_http::load_machine_state(&machine, &store)?;
                if let Some(history) = state["history"].as_array_mut() {
                    if history.len() >= KEPT_RESPONSES {
                        if let Some(old) = history[KEPT_RESPONSES - 1].as_object_mut() {
                            old.remove("response");
                        }
                    }
                    history.insert(0, entry.take());
                    history.truncate(limit);
                }
                if let Some(cookies) = cookies {
                    state["cookies"] = Value::Array(cookies);
                }
                dawsha_http::save_machine_state(&machine, &state, &store)
            })
            .join()
            .unwrap_or_else(|_| Err("The HTTP save worker stopped unexpectedly.".to_owned()))
        },
        move |result| super::for_project(asked.clone(), HttpMsg::HistorySaved(result)),
    )
}

/// The open project's workspace after a kept run: its history and cookies join what is shown.
pub(super) fn run_kept(
    app: &mut App,
    owner: Option<String>,
    entries: Vec<Value>,
    cookies: Vec<Value>,
) {
    if owner != app.http.owner {
        return;
    }
    app.http.cookies = cookies;
    for entry in entries.into_iter().rev() {
        if !app.http.history.iter().any(|old| old["id"] == entry["id"]) {
            app.http.history.insert(0, entry);
        }
    }
    app.http.history.truncate(app.settings.http.history_limit);
}
