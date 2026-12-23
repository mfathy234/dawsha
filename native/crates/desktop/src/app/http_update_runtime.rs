//! Handles sending, collection runs, mocks, cookies and WebSocket messages.

use super::*;

/// Updates the HTTP actions that run requests or manage their results.
pub(super) fn update_runtime(app: &mut crate::app::App, message: HttpMsg) -> Task<crate::app::Msg> {
    match message {
        HttpMsg::PaneResized(layout, split, ratio) => {
            match layout {
                HttpLayout::Side | HttpLayout::Code => {
                    app.http.split_grids.side.resize(split, ratio)
                }
                HttpLayout::Stack => app.http.split_grids.stack.resize(split, ratio),
            }
            Task::none()
        }
        HttpMsg::Send => crate::app::http_run::send(app),
        HttpMsg::DiskChanged(changed) => super::disk::changed(app, changed),
        HttpMsg::Reloaded(result) => super::disk::reloaded(app, result),
        HttpMsg::DiskAsk(ask) => {
            app.http.disk_state.ask = ask;
            Task::none()
        }
        HttpMsg::DiskKeep => {
            app.http.disk_state.conflicts.clear();
            Task::none()
        }
        HttpMsg::DiskConfirm => super::disk::confirm(app),
        HttpMsg::TrustScripts(trust) => {
            let Some(ask) = app.http.trust_ask.take() else {
                return Task::none();
            };
            let mut saved = Task::none();
            if trust {
                if let Some(workspace) = app.http.workspace.as_mut() {
                    dawsha_http::add_trust(&mut workspace["trustedScripts"], &ask.entry);
                    saved = persist_trust(app, ask.entry);
                }
            }
            let next = if ask.run {
                super::runs::run_trusting(app, !trust)
            } else {
                crate::app::http_run::send_trusting(app, !trust)
            };
            Task::batch([saved, next])
        }
        HttpMsg::TrustSaved(result) => {
            if let Err(error) = result {
                app.http.error = Some(error);
            }
            Task::none()
        }
        HttpMsg::Exchanged(done) => {
            if done.seq != app.http.send_seq || !app.http.sending {
                if app.http.detached_sends.remove(&done.seq) {
                    return super::detached::finish_send(app, *done);
                }
                return Task::none();
            }
            let SendDone {
                response,
                request,
                secrets,
                effects,
                cookies,
                ..
            } = *done;
            let saved = apply_effects(app, &effects);
            let jar = if cookies == app.http.cookies {
                Task::none()
            } else {
                app.http.cookies = cookies;
                persist_cookies(app)
            };
            app.http.sent_request = Some(request);
            app.http.sent_secrets = secrets;
            let shown = update_runtime(app, HttpMsg::Sent(response));
            Task::batch([saved, jar, shown])
        }
        HttpMsg::OAuthDone(effects, result) => {
            if effects.owner != app.http.owner {
                return Task::none();
            }
            let saved = apply_effects(app, &effects);
            match result {
                Ok(seconds) => {
                    app.http.error = None;
                    app.http.notice = Some(seconds.map_or_else(
                        || "Access token stored securely.".to_owned(),
                        |seconds| {
                            format!(
                                "Access token stored. Expires in {} min.",
                                seconds.saturating_add(59) / 60
                            )
                        },
                    ));
                }
                Err(error) => app.http.error = Some(error),
            }
            saved
        }
        HttpMsg::ToggleIncludeSecrets => {
            app.http.include_secrets = !app.http.include_secrets;
            Task::none()
        }
        HttpMsg::Sent(result) => {
            app.http.sending = false;
            app.http.send_cancel = None;
            let response = match result {
                Ok(response) => response,
                Err(error) => json!({"error": error}),
            };
            // A cancelled send goes back to the empty pane.
            let cancelled = response["error"] == CANCELLED;
            let request = app
                .http
                .sent_request
                .take()
                .or_else(|| serde_json::from_str::<Value>(&app.http.editor.text()).ok());
            let request_id = app.http.sent_request_id.take();
            let tab_id = app.http.sent_tab_id.take();
            let collection_id = app.http.sent_collection_id.take();
            let secrets = std::mem::take(&mut app.http.sent_secrets);
            let shown = (!cancelled).then(|| response.clone());
            if app.http.request_tab_id == tab_id {
                app.http.response = shown;
            } else if let Some(id) = tab_id.as_ref() {
                if let Some(tab) = app.http.request_tabs.get_mut(id) {
                    tab.response = shown;
                }
            }
            if !cancelled {
                super::results::log_send(&mut app.http, &response, request.as_ref(), &secrets);
            }
            if let Some(request) = request {
                let request_id = request_id
                    .or_else(|| app.http.request_id.clone())
                    .or_else(|| request.get("id").and_then(Value::as_str).map(str::to_owned));
                let entry = history_entry(
                    &response,
                    &request,
                    &secrets,
                    (request_id, collection_id),
                    None,
                );
                return Task::batch([remember(app, entry), persist_tabs(app)]);
            }
            persist_tabs(app)
        }
        HttpMsg::CancelSend => {
            if let Some(cancel) = &app.http.send_cancel {
                cancel.store(true, Ordering::Relaxed);
            }
            if app.http.sending {
                // The answer of the dropped send is ignored when it arrives.
                app.http.send_seq = app.http.send_seq.wrapping_add(1);
                return update_runtime(app, HttpMsg::Sent(Err(CANCELLED.to_owned())));
            }
            Task::none()
        }
        HttpMsg::RunnerIterations(value) => {
            if let Ok(number) = value.trim().parse::<usize>() {
                app.http.runner_iterations = Some(number.clamp(1, 10_000));
            }
            app.http.results.iterations = Some(value);
            Task::none()
        }
        HttpMsg::RunnerDelay(value) => {
            if let Ok(number) = value.trim().parse::<u64>() {
                app.http.runner_delay_ms = number.min(3_600_000);
            }
            app.http.results.delay = Some(value);
            Task::none()
        }
        HttpMsg::RunnerStopOnFailure(value) => {
            app.http.runner_stop_on_failure = value;
            Task::none()
        }
        HttpMsg::RunnerToggleRequest(id) => {
            if app.http.runner_skipped.iter().any(|item| item == &id) {
                app.http.runner_skipped.retain(|item| item != &id);
            } else {
                app.http.runner_skipped.push(id);
            }
            Task::none()
        }
        HttpMsg::RunnerMoveRequest(id, up) => {
            if let Err(error) = super::runs::move_runner_request(&mut app.http, &id, up) {
                app.http.error = Some(error);
            }
            Task::none()
        }
        HttpMsg::PickRunnerData => pick_runner_data(app),
        HttpMsg::RunnerDataPicked(result) => {
            match result {
                Ok(path) => app.http.runner_data_file = path,
                Err(error) => app.http.error = Some(error),
            }
            Task::none()
        }
        HttpMsg::RunCollection => {
            app.http.results.iterations = None;
            app.http.results.delay = None;
            super::runs::run_collection(app)
        }
        HttpMsg::RunnerScope(collection, folder) => {
            app.http.runner_collection = Some(collection);
            app.http.runner_folder = folder;
            app.http.runner_order.clear();
            app.http.runner_skipped.clear();
            app.http.progress = None;
            app.http.viewing = None;
            Task::none()
        }
        HttpMsg::RunnerSaveResponses(on) => {
            app.http.runner_skip_responses = !on;
            Task::none()
        }
        HttpMsg::RunnerKeepVariables(on) => {
            app.http.runner_keep_variables = on;
            Task::none()
        }
        HttpMsg::RunEffects(effects) => super::detached::keep_effects(app, *effects),
        HttpMsg::RunKept(owner, entries, cookies) => {
            super::detached::run_kept(app, owner, entries, cookies);
            Task::none()
        }
        message @ (HttpMsg::RunProgress(..)
        | HttpMsg::RunStepDone(..)
        | HttpMsg::RunFinished(..)
        | HttpMsg::ListRuns
        | HttpMsg::RunsListed(..)
        | HttpMsg::OpenRun(_)
        | HttpMsg::CloseRun
        | HttpMsg::ExportRun) => super::runs::update(app, message),
        HttpMsg::CancelRun => {
            if let Some(cancel) = &app.http.run_cancel {
                cancel.store(true, Ordering::Relaxed);
            }
            Task::none()
        }
        HttpMsg::Mock(message) => super::mocks::update(app, message),
        HttpMsg::AskClearCookies => {
            app.http.confirm_clear_cookies = true;
            Task::none()
        }
        HttpMsg::CancelClearCookies => {
            app.http.confirm_clear_cookies = false;
            Task::none()
        }
        HttpMsg::ConfirmClearCookies => {
            app.http.confirm_clear_cookies = false;
            update_cookies(app, None)
        }
        HttpMsg::DeleteCookie(name, domain, path) => {
            app.http.delete_cookie = Some((name, domain, path));
            Task::none()
        }
        HttpMsg::CancelDeleteCookie => {
            app.http.delete_cookie = None;
            Task::none()
        }
        HttpMsg::ConfirmDeleteCookie => match app.http.delete_cookie.take() {
            Some(cookie) => update_cookies(app, Some(cookie)),
            None => Task::none(),
        },
        HttpMsg::AskDeleteCollection => {
            app.http.delete_collection = app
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
                .and_then(|item| {
                    Some((
                        item.get("id")?.as_str()?.to_owned(),
                        item.get("name")?.as_str()?.to_owned(),
                    ))
                });
            Task::none()
        }
        HttpMsg::CancelDeleteCollection => {
            app.http.delete_collection = None;
            Task::none()
        }
        HttpMsg::ConfirmDeleteCollection => {
            if let Some((id, _)) = app.http.delete_collection.take() {
                if let Some(workspace) = app.http.workspace.as_mut() {
                    let before = Box::new(workspace.clone());
                    if let Err(error) = dawsha_http::delete_collection(workspace, &id) {
                        app.http.error = Some(error);
                    } else {
                        app.http.collection_id = workspace["collections"]
                            .as_array()
                            .and_then(|items| items.first())
                            .and_then(|item| item["id"].as_str())
                            .map(str::to_owned);
                        app.http.request_id = None;
                        app.http.delete_undo = Some(before);
                        return save_workspace(app);
                    }
                }
            }
            Task::none()
        }
        HttpMsg::AskDeleteEnvironment(id) => {
            app.http.delete_environment = app
                .http
                .workspace
                .as_ref()
                .and_then(|workspace| workspace.get("environments"))
                .and_then(Value::as_array)
                .and_then(|items| items.iter().find(|item| item["id"].as_str() == Some(&id)))
                .and_then(|item| Some((id, item["name"].as_str()?.to_owned())));
            Task::none()
        }
        HttpMsg::CancelDeleteEnvironment => {
            app.http.delete_environment = None;
            Task::none()
        }
        HttpMsg::ConfirmDeleteEnvironment => {
            if let Some((id, _)) = app.http.delete_environment.take() {
                if let Some(workspace) = app.http.workspace.as_mut() {
                    let before = Box::new(workspace.clone());
                    if let Err(error) = dawsha_http::delete_environment(workspace, &id) {
                        app.http.error = Some(error);
                    } else {
                        if app.http.env_edit.as_deref() == Some(id.as_str()) {
                            app.http.env_edit = None;
                        }
                        app.http.delete_undo = Some(before);
                        return save_workspace(app);
                    }
                }
            }
            Task::none()
        }
        HttpMsg::ConnectWebSocket => connect_websocket(app),
        HttpMsg::WebSocketConnected(attempt, result) => {
            // The answer of a replaced or abandoned attempt is closed unheard.
            let Some(socket) =
                super::http_websocket::socket_of(app, &attempt).filter(|socket| socket.connecting)
            else {
                return super::http_websocket::close_session(result.ok());
            };
            socket.connecting = false;
            match result {
                Ok(session) => {
                    socket.log.clear();
                    socket.log.push(json!({
                        "connectionId": session.id,
                        "kind":"open",
                        "at":crate::services_ui::now_millis(),
                        "text":"Connected"
                    }));
                    let events = dawsha_http::ws_events(session.clone());
                    socket.session = Some(session);
                    app.http.error = None;
                    return Task::run(events, |event| {
                        crate::app::Msg::Http(HttpMsg::WebSocketEvent(event))
                    });
                }
                Err(error) => socket.log.push(json!({
                    "connectionId": attempt,
                    "kind":"error",
                    "at":crate::services_ui::now_millis(),
                    "text":error
                })),
            }
            Task::none()
        }
        HttpMsg::WebSocketEvent(event) => {
            let socket = event
                .get("connectionId")
                .and_then(Value::as_str)
                .and_then(|id| super::http_websocket::socket_of(app, id));
            if let Some(socket) = socket {
                socket.log.push(event.clone());
                if socket.log.len() > 200 {
                    socket.log.remove(0);
                }
                if matches!(
                    event.get("kind").and_then(Value::as_str),
                    Some("close" | "error")
                ) {
                    socket.session = None;
                }
            }
            Task::none()
        }
        HttpMsg::DisconnectWebSocket => {
            let Some(socket) = super::http_websocket::active(app) else {
                return Task::none();
            };
            socket.connecting = false;
            if let Some(session) = socket.session.take() {
                let id = session.id.clone();
                return crate::work::perform(
                    async move { dawsha_http::ws_close(&session).await },
                    move |event| {
                        crate::app::Msg::Http(HttpMsg::WebSocketEvent(event.unwrap_or_else(
                            |error| json!({"connectionId":id,"kind":"error","text":error}),
                        )))
                    },
                );
            }
            Task::none()
        }
        HttpMsg::WebSocketMessage(message) => {
            if let Some(tab) = app.http.request_tab_id.clone() {
                app.http.sockets.entry(tab).or_default().message = message;
            }
            Task::none()
        }
        HttpMsg::SendWebSocketMessage => {
            let Some(socket) = super::http_websocket::active(app) else {
                return Task::none();
            };
            let Some(session) = socket.session.clone() else {
                return Task::none();
            };
            let message = std::mem::take(&mut socket.message);
            if message.is_empty() {
                return Task::none();
            }
            let id = session.id.clone();
            crate::work::perform(
                async move { dawsha_http::ws_send(&session, &message).await },
                move |event| {
                    crate::app::Msg::Http(HttpMsg::WebSocketEvent(event.unwrap_or_else(
                        |error| json!({"connectionId":id,"kind":"error","text":error}),
                    )))
                },
            )
        }
        _ => Task::none(),
    }
}

const CANCELLED: &str = "Request cancelled.";

pub(super) const KEPT_RESPONSES: usize = 100;
const KEPT_BODY_CHARS: usize = 200_000;

/// The response as the history keeps it; it arrives masked, and a long body is cut.
pub(super) fn kept_response(response: &Value) -> Value {
    let mut kept = response.clone();
    let long = kept["bodyText"].as_str().and_then(|body| {
        body.char_indices()
            .nth(KEPT_BODY_CHARS)
            .map(|(end, _)| body[..end].to_owned())
    });
    if let Some(cut) = long {
        kept["bodyText"] = Value::String(cut);
        kept["truncated"] = Value::Bool(true);
    }
    kept
}

/// One line of the history: what was sent, how it went, and who sent it. `pane` is the session it was sent from.
pub(super) fn history_entry(
    response: &Value,
    request: &Value,
    secrets: &[String],
    saved: (Option<String>, Option<String>),
    pane: Option<&str>,
) -> Value {
    let url = response
        .get("sent")
        .and_then(|sent| sent.get("url"))
        .and_then(Value::as_str)
        .or_else(|| request.get("url").and_then(Value::as_str))
        .unwrap_or("");
    let mut caller = json!({"kind":"user"});
    if let Some(pane) = pane {
        caller["paneId"] = json!(pane);
    }
    let mut entry = json!({
        "id": fresh_id("history"),
        "at": now_millis(),
        "method": request.get("method").and_then(Value::as_str).unwrap_or("GET"),
        "url": dawsha_http::mask_text(url, secrets),
        "status": response.get("status").cloned().unwrap_or(Value::Null),
        "totalMs": response
            .get("timing")
            .and_then(|timing| timing.get("totalMs"))
            .cloned()
            .unwrap_or(Value::Null),
        "bodyBytes": response.get("bodyBytes").cloned().unwrap_or(Value::Null),
        "caller": caller,
        "paneId": pane,
        "requestId": saved.0,
        "collectionId": saved.1
    });
    // Masked before it is cut short, so no half of a secret is kept.
    entry["response"] = kept_response(&dawsha_http::mask_secrets(response, secrets));
    entry
}

/// Puts a call at the top of the history and writes it.
pub(super) fn remember(app: &mut crate::app::App, entry: Value) -> Task<crate::app::Msg> {
    app.http.history.insert(0, entry);
    // Only the newest calls keep their response, so the machine file stays small.
    if let Some(old) = app.http.history.get_mut(KEPT_RESPONSES) {
        if let Some(old) = old.as_object_mut() {
            old.remove("response");
        }
    }
    app.http.history.truncate(app.settings.http.history_limit);
    persist_history(app)
}

/// Writes what a send changed into the open workspace, keeping edits made meanwhile.
pub(super) fn apply_effects(app: &mut crate::app::App, effects: &Effects) -> Task<crate::app::Msg> {
    let Some(workspace) = app.http.workspace.as_mut() else {
        return Task::none();
    };
    if dawsha_http::merge_script_scopes(
        workspace,
        &effects.before,
        &effects.after,
        effects.collection_id.as_deref(),
        effects.environment_id.as_deref(),
    ) {
        crate::app::http_editor::refresh_variables(&mut app.http);
        return save_workspace(app);
    }
    Task::none()
}
