//! Loads and saves HTTP workspace machine data with one serialized writer.

use super::*;

pub(super) fn paths(app: &crate::app::App) -> (PathBuf, PathBuf, PathBuf) {
    let owner = app.http.owner.as_deref();
    let data = dawsha_supervisor::paths::data_dir();
    (
        dawsha_http::workspace_root(owner),
        dawsha_http::machine_file(&data, owner),
        data.join("secrets"),
    )
}

pub(super) fn machine_state_lock() -> Result<MutexGuard<'static, ()>, String> {
    MACHINE_STATE_LOCK
        .lock()
        .map_err(|_| "The HTTP machine data lock is unavailable.".to_owned())
}

pub(super) fn import_curl_file(app: &crate::app::App) -> Task<crate::app::Msg> {
    let root = dawsha_http::workspace_root(app.http.owner.as_deref());
    Task::perform(
        async move {
            let Some(file) = rfd::AsyncFileDialog::new()
                .set_title("Import cURL request")
                .set_directory(&root)
                .add_filter("Text", &["txt", "curl", "http"])
                .pick_file()
                .await
            else {
                return Ok(None);
            };
            let path = file.path().to_path_buf();
            std::thread::spawn(move || {
                let canonical_root = root
                    .canonicalize()
                    .map_err(|_| "The HTTP workspace folder could not be resolved.".to_owned())?;
                let canonical_file = path
                    .canonicalize()
                    .map_err(|_| "The selected cURL file could not be resolved.".to_owned())?;
                if !canonical_file.starts_with(&canonical_root) {
                    return Err(
                        "The selected file must be inside the HTTP workspace folder.".into(),
                    );
                }
                let text = std::fs::read_to_string(canonical_file)
                    .map_err(|_| "The selected cURL file could not be read as UTF-8.".to_owned())?;
                dawsha_http::import_curl(&text, false)
                    .map(|(request, secrets)| json!({"request": request, "secrets": secrets}))
            })
            .join()
            .unwrap_or_else(|_| Err("The cURL import worker stopped unexpectedly.".to_owned()))
            .map(Some)
        },
        |result| crate::app::Msg::Http(HttpMsg::ImportedCurl(result)),
    )
}

pub(super) fn pick_runner_data(app: &crate::app::App) -> Task<crate::app::Msg> {
    let root = dawsha_http::workspace_root(app.http.owner.as_deref());
    Task::perform(
        async move {
            let Some(file) = rfd::AsyncFileDialog::new()
                .set_title("Choose runner data file")
                .set_directory(&root)
                .add_filter("CSV or JSON", &["csv", "json"])
                .pick_file()
                .await
            else {
                return Ok(None);
            };
            let path = file.path().to_path_buf();
            let result = std::thread::spawn(move || {
                let canonical_root = root
                    .canonicalize()
                    .map_err(|_| "The HTTP workspace folder could not be resolved.".to_owned())?;
                let canonical_file = path
                    .canonicalize()
                    .map_err(|_| "The runner data file could not be resolved.".to_owned())?;
                if !canonical_file.starts_with(&canonical_root) {
                    return Err(
                        "The runner data file must be inside the HTTP workspace folder.".into(),
                    );
                }
                Ok(canonical_file.to_string_lossy().into_owned())
            })
            .join()
            .unwrap_or_else(|_| {
                Err("The runner data file worker stopped unexpectedly.".to_owned())
            })?;
            Ok(Some(result))
        },
        |result| crate::app::Msg::Http(HttpMsg::RunnerDataPicked(result)),
    )
}

pub(super) fn load(app: &mut crate::app::App) -> Task<crate::app::Msg> {
    let folder = app.settings.folder.clone();
    if app.http.owner != folder {
        forget(&mut app.http);
        app.http.owner = folder.clone();
    } else if app.http.loading {
        return Task::none();
    }
    app.http.loading = true;
    app.http.error = None;
    let (root, machine, secrets) = paths(app);
    let guard = app.http.disk.clone();
    Task::perform(
        async move {
            let store = crate::secrets::WindowsSecretStore::new(secrets);
            let scoped = dawsha_http::WorkspaceSecrets::new(&store, folder.as_deref());
            let _machine_lock = machine_state_lock()?;
            // Taken before the read: a change made meanwhile then refuses the next save instead of being missed.
            guard.remember(&root);
            let mut workspace =
                dawsha_http::load_workspace_with_secrets(&root, &machine, &store, &scoped)?;
            workspace["projectDir"] = folder.map_or(Value::Null, Value::String);
            let machine_state = dawsha_http::load_machine_state(&machine, &store)?;
            let cookies = machine_state
                .get("cookies")
                .and_then(Value::as_array)
                .cloned()
                .unwrap_or_default();
            let history = machine_state
                .get("history")
                .and_then(Value::as_array)
                .cloned()
                .unwrap_or_default();
            let tabs = dawsha_http::load_tabs(&machine_state);
            let stored_layout = machine_state
                .get("httpLayout")
                .and_then(Value::as_str)
                .unwrap_or("side");
            let layout = if stored_layout == "stack" {
                HttpLayout::Stack
            } else {
                HttpLayout::Side
            };
            let code_open = machine_state
                .get("httpCodeOpen")
                .and_then(Value::as_bool)
                .unwrap_or(stored_layout == "code");
            Ok((workspace, cookies, history, layout, code_open, tabs))
        },
        |result| crate::app::Msg::Http(HttpMsg::Loaded(result)),
    )
}

pub(super) fn persist_history(app: &crate::app::App) -> Task<crate::app::Msg> {
    let history = app.http.history.clone();
    let (_, machine, secrets) = paths(app);
    Task::perform(
        async move {
            std::thread::spawn(move || {
                let store = crate::secrets::WindowsSecretStore::new(secrets);
                let _machine_lock = machine_state_lock()?;
                let mut state = dawsha_http::load_machine_state(&machine, &store)?;
                state["history"] = Value::Array(history);
                dawsha_http::save_machine_state(&machine, &state, &store)
            })
            .join()
            .unwrap_or_else(|_| Err("The HTTP history worker stopped unexpectedly.".to_owned()))
        },
        |result| crate::app::Msg::Http(HttpMsg::HistorySaved(result)),
    )
}

pub(super) fn persist_layout(app: &crate::app::App) -> Task<crate::app::Msg> {
    let layout = match app.http.layout {
        HttpLayout::Side => "side",
        HttpLayout::Stack => "stack",
        HttpLayout::Code => "code",
    }
    .to_owned();
    let code_open = app.http.code_open;
    let (_, machine, secrets) = paths(app);
    Task::perform(
        async move {
            std::thread::spawn(move || {
                let store = crate::secrets::WindowsSecretStore::new(secrets);
                let _machine_lock = machine_state_lock()?;
                let mut state = dawsha_http::load_machine_state(&machine, &store)?;
                state["httpLayout"] = Value::String(layout);
                state["httpCodeOpen"] = Value::Bool(code_open);
                dawsha_http::save_machine_state(&machine, &state, &store)
            })
            .join()
            .unwrap_or_else(|_| Err("The HTTP layout worker stopped unexpectedly.".to_owned()))
        },
        |result| crate::app::Msg::Http(HttpMsg::LayoutSaved(result)),
    )
}

pub(super) fn persist_tabs(app: &crate::app::App) -> Task<crate::app::Msg> {
    let tabs = tabs_value(&app.http);
    let (_, machine, secrets) = paths(app);
    let version = TAB_PERSIST_VERSION.fetch_add(1, Ordering::Relaxed) + 1;
    Task::perform(
        async move {
            std::thread::spawn(move || {
                let _machine_lock = machine_state_lock()?;
                if TAB_PERSIST_VERSION.load(Ordering::Relaxed) != version {
                    return Ok(());
                }
                let store = crate::secrets::WindowsSecretStore::new(secrets);
                let mut state = dawsha_http::load_machine_state(&machine, &store)?;
                dawsha_http::save_tabs(&mut state, &tabs)?;
                dawsha_http::save_machine_state(&machine, &state, &store)
            })
            .join()
            .unwrap_or_else(|_| Err("The HTTP tab save worker stopped unexpectedly.".to_owned()))
        },
        |result| crate::app::Msg::Http(HttpMsg::TabsSaved(result)),
    )
}

pub(super) fn update_cookies(
    app: &mut crate::app::App,
    remove: Option<(String, String, String)>,
) -> Task<crate::app::Msg> {
    let (_, machine, secrets) = paths(app);
    Task::perform(
        async move {
            std::thread::spawn(move || {
                let _machine_lock = machine_state_lock()?;
                let store = crate::secrets::WindowsSecretStore::new(secrets);
                let mut state = dawsha_http::load_machine_state(&machine, &store)?;
                let mut cookies = state
                    .get("cookies")
                    .and_then(Value::as_array)
                    .cloned()
                    .unwrap_or_default();
                if let Some((name, domain, path)) = remove {
                    cookies.retain(|cookie| {
                        cookie["name"].as_str() != Some(&name)
                            || cookie["domain"].as_str() != Some(&domain)
                            || cookie["path"].as_str() != Some(&path)
                    });
                } else {
                    cookies.clear();
                }
                state["cookies"] = Value::Array(cookies.clone());
                dawsha_http::save_machine_state(&machine, &state, &store)?;
                Ok(cookies)
            })
            .join()
            .unwrap_or_else(|_| Err("The cookie update worker stopped unexpectedly.".to_owned()))
        },
        |result| crate::app::Msg::Http(HttpMsg::CookiesUpdated(result)),
    )
}

pub(super) fn save(app: &mut crate::app::App) -> Task<crate::app::Msg> {
    let Some(mut workspace) = app.http.workspace.clone() else {
        return Task::none();
    };
    let Some(collection_id) = app.http.collection_id.clone() else {
        app.http.error = Some("Choose a collection before saving this request.".to_owned());
        return Task::none();
    };
    let mut request = match crate::app::http_editor::edited_request(&app.http) {
        Ok(request) => request,
        Err(error) => {
            app.http.error = Some(error);
            return Task::none();
        }
    };
    let script_key = if app.http.script_phase {
        "preRequest"
    } else {
        "postResponse"
    };
    request["scripts"][script_key] = Value::String(app.http.script_editor.text());
    let request_id = app
        .http
        .request_id
        .clone()
        .unwrap_or_else(|| fresh_id("request"));
    let previous_tab_id = app.http.request_tab_id.clone();
    let existing_request_id = app.http.request_id.clone();
    let previous_id = if app.http.request_is_new {
        None
    } else {
        existing_request_id.as_deref()
    };
    request["id"] = Value::String(request_id.clone());
    let Some(collection) = workspace
        .get_mut("collections")
        .and_then(Value::as_array_mut)
        .and_then(|items| {
            items
                .iter_mut()
                .find(|item| item.get("id").and_then(Value::as_str) == Some(&collection_id))
        })
    else {
        app.http.error = Some("The selected collection was not found.".to_owned());
        return Task::none();
    };
    if let Err(error) = dawsha_http::save_request(collection, previous_id, request.clone()) {
        app.http.error = Some(error);
        return Task::none();
    }
    app.http.request_id = Some(request_id.clone());
    app.http.request_tab_id = Some(request_id.clone());
    app.http.request_is_new = false;
    app.http.request_is_dirty = false;
    if let Some(previous_tab_id) = previous_tab_id.filter(|id| id != &request_id) {
        app.http.request_tabs.remove(&previous_tab_id);
        app.http.open_requests.retain(|id| id != &previous_tab_id);
    }
    app.http.request_tabs.remove(&request_id);
    if !app
        .http
        .open_requests
        .iter()
        .any(|open| open == &request_id)
    {
        app.http.open_requests.push(request_id);
    }
    app.http.editor = text_editor::Content::with_text(&request.to_string());
    app.http.workspace = Some(workspace);
    save_workspace(app)
}

pub(super) fn save_workspace(app: &mut crate::app::App) -> Task<crate::app::Msg> {
    let Some(workspace) = app.http.workspace.clone() else {
        return Task::none();
    };
    let (root, machine, secrets) = paths(app);
    let guard = app.http.disk.clone();
    let owner = app.http.owner.clone();
    Task::perform(
        async move {
            let store = crate::secrets::WindowsSecretStore::new(secrets);
            let scoped = dawsha_http::WorkspaceSecrets::new(&store, owner.as_deref());
            let _machine_lock = machine_state_lock()?;
            guard.save(&root, || {
                dawsha_http::save_workspace_with_secrets(
                    &root, &workspace, &machine, &store, &scoped,
                )
            })
        },
        |result| crate::app::Msg::Http(HttpMsg::Saved(result)),
    )
}

pub(super) fn persist_cookies(app: &crate::app::App) -> Task<crate::app::Msg> {
    let cookies = app.http.cookies.clone();
    let (_, machine, secrets) = paths(app);
    Task::perform(
        async move {
            std::thread::spawn(move || {
                let _machine_lock = machine_state_lock()?;
                let store = crate::secrets::WindowsSecretStore::new(secrets);
                let mut state = dawsha_http::load_machine_state(&machine, &store)?;
                state["cookies"] = Value::Array(cookies.clone());
                dawsha_http::save_machine_state(&machine, &state, &store)?;
                Ok(cookies)
            })
            .join()
            .unwrap_or_else(|_| Err("The cookie update worker stopped unexpectedly.".to_owned()))
        },
        |result| crate::app::Msg::Http(HttpMsg::CookiesUpdated(result)),
    )
}

pub(super) fn persist_trust(app: &crate::app::App, entry: String) -> Task<crate::app::Msg> {
    let (_, machine, secrets) = paths(app);
    Task::perform(
        async move {
            std::thread::spawn(move || {
                let _machine_lock = machine_state_lock()?;
                let store = crate::secrets::WindowsSecretStore::new(secrets);
                dawsha_http::save_script_trust(&machine, &store, &entry)
            })
            .join()
            .unwrap_or_else(|_| Err("The trust save worker stopped unexpectedly.".to_owned()))
        },
        |result| crate::app::Msg::Http(HttpMsg::TrustSaved(result)),
    )
}

/// Drops everything read from one workspace before another one is shown.
fn forget(state: &mut HttpState) {
    for cancel in [&state.send_cancel, &state.run_cancel]
        .into_iter()
        .flatten()
    {
        cancel.store(true, Ordering::Relaxed);
    }
    state.send_seq = state.send_seq.wrapping_add(1);
    state.send_cancel = None;
    state.quick.forget();
    state.sending = false;
    state.run_cancel = None;
    state.running = false;
    state.progress = None;
    state.runner_order.clear();
    state.run_id = None;
    state.revealed = None;
    state.runs.clear();
    state.viewing = None;
    state.runner_skipped.clear();
    state.runner_data_file = None;
    state.workspace = None;
    state.collection_id = None;
    state.expanded_collections.clear();
    state.request_id = None;
    state.request_tab_id = None;
    state.open_requests.clear();
    state.request_tabs.clear();
    state.request_is_dirty = false;
    state.response = None;
    state.history.clear();
    state.history_selected = None;
    state.cookies.clear();
    state.sent_request = None;
    state.sent_request_id = None;
    state.sent_tab_id = None;
    state.sent_collection_id = None;
    state.sent_secrets.clear();
    state.delete_undo = None;
    state.delete_request = None;
    state.delete_collection = None;
    state.delete_environment = None;
    state.delete_variable = None;
    state.delete_cookie = None;
    state.delete_folder = None;
    state.env_edit = None;
    state.env_dirty = false;
    state.trust_ask = None;
    state.disk_state = Default::default();
}
