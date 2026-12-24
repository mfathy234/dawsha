//! Follows the workspace files. Nothing typed is dropped and nothing on disk is replaced unasked.

use super::super::http_editor::{select_first_request, select_request, store_active_tab};
use super::http_persistence::{machine_state_lock, paths, save_workspace};
use super::http_tabs::{saved_request, script_of};
use super::{DiskAsk, HttpMsg};
use crate::app::{App, Msg};
use crate::files_load::{DiskStamp, WorkspaceGuard};
use iced::Task;
use serde_json::Value;
use std::time::{Duration, Instant};

const EVERY: Duration = Duration::from_secs(2);

/// Looks at the files while the HTTP page is open.
pub(in crate::app) fn tick(app: &mut App) -> Task<Msg> {
    let state = &app.http.disk_state;
    if app.layout != crate::app::Layout::Http
        || app.http.workspace.is_none()
        || state.busy
        || state.held
        || state.checked.is_some_and(|at| at.elapsed() < EVERY)
    {
        return Task::none();
    }
    app.http.disk_state.busy = true;
    app.http.disk_state.checked = Some(Instant::now());
    let (root, ..) = paths(app);
    let guard = app.http.disk.clone();
    crate::work::perform(
        async move {
            std::thread::spawn(move || guard.changed(&root))
                .join()
                .unwrap_or(false)
        },
        |changed| Msg::Http(HttpMsg::DiskChanged(changed)),
    )
}

pub(super) fn changed(app: &mut App, changed: bool) -> Task<Msg> {
    app.http.disk_state.busy = false;
    if !changed {
        return Task::none();
    }
    // Typed variables are on their way to disk; that write is refused and asks.
    if app.http.env_dirty {
        return Task::none();
    }
    reload(app)
}

fn reload(app: &mut App) -> Task<Msg> {
    app.http.disk_state.busy = true;
    let (root, machine, secrets) = paths(app);
    let owner = app.http.owner.clone();
    crate::work::perform(
        async move {
            std::thread::spawn(move || {
                let store = crate::secrets::WindowsSecretStore::new(secrets);
                let scoped = dawsha_http::WorkspaceSecrets::new(&store, owner.as_deref());
                let _machine_lock = machine_state_lock()?;
                let stamp: DiskStamp = WorkspaceGuard::stamp(&root);
                let mut workspace =
                    dawsha_http::load_workspace_with_secrets(&root, &machine, &store, &scoped)?;
                workspace["projectDir"] = owner.map_or(Value::Null, Value::String);
                Ok((workspace, stamp))
            })
            .join()
            .unwrap_or_else(|_| Err("The HTTP reload worker stopped unexpectedly.".to_owned()))
        },
        |result| Msg::Http(HttpMsg::Reloaded(result)),
    )
}

pub(super) fn reloaded(app: &mut App, result: Result<(Value, DiskStamp), String>) -> Task<Msg> {
    app.http.disk_state.busy = false;
    let (workspace, stamp) = match result {
        Ok(loaded) => loaded,
        // The files are left as they are and a save is still refused.
        Err(error) => {
            app.http.error = Some(error);
            return Task::none();
        }
    };
    if workspace["projectDir"].as_str() != app.http.owner.as_deref() || app.http.env_dirty {
        return Task::none();
    }
    let (root, ..) = paths(app);
    app.http.disk.accept(&root, stamp);
    merge(app, workspace);
    app.http.error = None;
    Task::none()
}

/// Puts the disk's version under the open tabs: clean tabs follow it, edited ones keep their text.
fn merge(app: &mut App, workspace: Value) {
    let state = &mut app.http;
    store_active_tab(state);
    let active = state.request_tab_id.clone();
    let Some(before) = state.workspace.replace(workspace) else {
        return;
    };
    let after = state.workspace.clone().unwrap_or(Value::Null);
    let mut gone = Vec::new();
    for (id, tab) in &mut state.request_tabs {
        if tab.is_new {
            continue;
        }
        let old = saved_request(&before, &tab.collection_id, id);
        let new = saved_request(&after, &tab.collection_id, id);
        if tab.dirty {
            if old != new && !state.disk_state.conflicts.contains(id) {
                state.disk_state.conflicts.push(id.clone());
            }
        } else if let Some(request) = new {
            tab.editor_text = request.to_string();
            tab.script_text = script_of(request, tab.script_phase);
        } else {
            gone.push(id.clone());
        }
    }
    for id in &gone {
        state.request_tabs.remove(id);
        state.open_requests.retain(|open| open != id);
    }
    let known = |id: &str| {
        after["collections"]
            .as_array()
            .is_some_and(|all| all.iter().any(|item| item["id"] == id))
    };
    if !state.collection_id.as_deref().is_some_and(known) {
        state.collection_id = after["collections"][0]["id"].as_str().map(str::to_owned);
    }
    match active.filter(|id| !gone.contains(id)) {
        Some(id) if state.request_tabs.contains_key(&id) => select_request(state, &id),
        _ => {
            state.request_tab_id = None;
            match state.open_requests.last().cloned() {
                Some(id) => select_request(state, &id),
                None => select_first_request(state),
            }
        }
    }
}

/// Yes to the open question.
pub(super) fn confirm(app: &mut App) -> Task<Msg> {
    match app.http.disk_state.ask.take() {
        Some(DiskAsk::Load) => {
            for tab in app.http.request_tabs.values_mut() {
                tab.dirty = false;
            }
            app.http.request_is_dirty = false;
            app.http.env_dirty = false;
            app.http.disk_state.conflicts.clear();
            app.http.disk_state.held = false;
            reload(app)
        }
        Some(DiskAsk::Overwrite) if app.http.disk_state.held => {
            app.http.disk_state.held = false;
            let (root, ..) = paths(app);
            app.http.disk.accept(&root, WorkspaceGuard::stamp(&root));
            save_workspace(app)
        }
        Some(DiskAsk::Overwrite) => {
            if let Some(id) = &app.http.request_tab_id {
                app.http.disk_state.conflicts.retain(|item| item != id);
            }
            super::update(app, HttpMsg::Save)
        }
        None => Task::none(),
    }
}
