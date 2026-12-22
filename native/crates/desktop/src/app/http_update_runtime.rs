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
        HttpMsg::Sent(result) => {
            app.http.sending = false;
            app.http.send_cancel = None;
            let response = match result {
                Ok(response) => response,
                Err(error) => json!({"error": error}),
            };
            let request = app
                .http
                .sent_request
                .take()
                .or_else(|| serde_json::from_str::<Value>(&app.http.editor.text()).ok());
            let request_id = app.http.sent_request_id.take();
            let tab_id = app.http.sent_tab_id.take();
            let collection_id = app.http.sent_collection_id.take();
            let secrets = std::mem::take(&mut app.http.sent_secrets);
            if app.http.request_tab_id == tab_id {
                app.http.response = Some(response.clone());
            } else if let Some(id) = tab_id.as_ref() {
                if let Some(tab) = app.http.request_tabs.get_mut(id) {
                    tab.response = Some(response.clone());
                }
            }
            if let Some(request) = request {
                let url = response
                    .get("sent")
                    .and_then(|sent| sent.get("url"))
                    .and_then(Value::as_str)
                    .or_else(|| request.get("url").and_then(Value::as_str))
                    .unwrap_or("");
                let status = response.get("status").cloned().unwrap_or(Value::Null);
                let total_ms = response
                    .get("timing")
                    .and_then(|timing| timing.get("totalMs"))
                    .cloned()
                    .unwrap_or(Value::Null);
                let body_bytes = response.get("bodyBytes").cloned().unwrap_or(Value::Null);
                let entry = json!({
                    "id": fresh_id("history"),
                    "at": now_millis(),
                    "method": request.get("method").and_then(Value::as_str).unwrap_or("GET"),
                    "url": mask_history_url(url, &secrets),
                    "status": status,
                    "totalMs": total_ms,
                    "bodyBytes": body_bytes,
                    "caller": {"kind":"user"},
                    "paneId": Value::Null,
                    "requestId": request_id
                        .or_else(|| app.http.request_id.clone())
                        .or_else(|| request.get("id").and_then(Value::as_str).map(str::to_owned)),
                    "collectionId": collection_id
                });
                app.http.history.insert(0, entry);
                app.http
                    .history
                    .truncate(dawsha_http::MACHINE_HISTORY_LIMIT);
                return Task::batch([persist_history(app), persist_tabs(app)]);
            }
            persist_tabs(app)
        }
        HttpMsg::CancelSend => {
            if let Some(cancel) = &app.http.send_cancel {
                cancel.store(true, Ordering::Relaxed);
            }
            Task::none()
        }
        HttpMsg::RunnerIterations(value) => {
            match value.parse::<usize>() {
                Ok(value) if (1..=10_000).contains(&value) => {
                    app.http.runner_iterations = Some(value);
                    app.http.error = None;
                }
                _ => app.http.error = Some("Iterations must be a number from 1 to 10000.".into()),
            }
            Task::none()
        }
        HttpMsg::RunnerDelay(value) => {
            match value.parse::<u64>() {
                Ok(value) if value <= 3_600_000 => {
                    app.http.runner_delay_ms = value;
                    app.http.error = None;
                }
                _ => app.http.error = Some("Delay must be a number from 0 to 3600000.".into()),
            }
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
            if let Err(error) = crate::app::http_run::move_runner_request(&mut app.http, &id, up) {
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
        HttpMsg::RunCollection => crate::app::http_run::run_collection(app),
        HttpMsg::RunProgress(progress) => {
            app.http.progress = Some(progress);
            Task::none()
        }
        HttpMsg::RunFinished(result) => {
            app.http.running = false;
            app.http.run_cancel = None;
            match result {
                Ok(steps) => {
                    if let Some(progress) = app.http.progress.as_mut() {
                        progress.steps = steps;
                        progress.done = true;
                    }
                }
                Err(error) => app.http.error = Some(error),
            }
            Task::none()
        }
        HttpMsg::CancelRun => {
            if let Some(cancel) = &app.http.run_cancel {
                cancel.store(true, Ordering::Relaxed);
            }
            Task::none()
        }
        HttpMsg::StartMock => start_mock(app),
        HttpMsg::StopMock => {
            if let (Some(manager), Some(server)) = (&app.http.mock_manager, &app.http.mock_server) {
                if let Err(error) = manager.stop(&server.id) {
                    app.http.error = Some(error);
                    return Task::none();
                }
            }
            app.http.mock_server = None;
            app.http.mock_manager = None;
            Task::none()
        }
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
            update_cookies(app, Some((name, domain, path)))
        }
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
                    if let Err(error) = dawsha_http::delete_collection(workspace, &id) {
                        app.http.error = Some(error);
                    } else {
                        app.http.collection_id = workspace["collections"]
                            .as_array()
                            .and_then(|items| items.first())
                            .and_then(|item| item["id"].as_str())
                            .map(str::to_owned);
                        app.http.request_id = None;
                    }
                }
                return save_workspace(app);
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
                    if let Err(error) = dawsha_http::delete_environment(workspace, &id) {
                        app.http.error = Some(error);
                    }
                }
                return save_workspace(app);
            }
            Task::none()
        }
        HttpMsg::ConnectWebSocket => connect_websocket(app),
        HttpMsg::WebSocketConnected(result) => {
            match result {
                Ok(session) => {
                    app.http.ws_connection_id = Some(session.id.clone());
                    app.http.ws_log.clear();
                    app.http.ws_log.push(json!({
                        "connectionId": session.id,
                        "kind":"open",
                        "at":std::time::SystemTime::now().duration_since(std::time::UNIX_EPOCH).map(|value| value.as_millis()).unwrap_or_default(),
                        "text":"Connected"
                    }));
                    let events = dawsha_http::ws_events(session.clone());
                    app.http.ws_session = Some(session);
                    app.http.error = None;
                    return Task::run(events, |event| {
                        crate::app::Msg::Http(HttpMsg::WebSocketEvent(event))
                    });
                }
                Err(error) => app.http.error = Some(error),
            }
            Task::none()
        }
        HttpMsg::WebSocketEvent(event) => {
            if app.http.ws_connection_id.as_deref()
                == event.get("connectionId").and_then(Value::as_str)
            {
                app.http.ws_log.push(event.clone());
                if app.http.ws_log.len() > 200 {
                    app.http.ws_log.remove(0);
                }
                if matches!(
                    event.get("kind").and_then(Value::as_str),
                    Some("close" | "error")
                ) {
                    app.http.ws_session = None;
                }
            }
            Task::none()
        }
        HttpMsg::DisconnectWebSocket => {
            if let Some(session) = app.http.ws_session.take() {
                let id = session.id.clone();
                return Task::perform(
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
            app.http.ws_message = message;
            Task::none()
        }
        HttpMsg::SendWebSocketMessage => {
            let Some(session) = app.http.ws_session.clone() else {
                return Task::none();
            };
            let message = std::mem::take(&mut app.http.ws_message);
            if message.is_empty() {
                return Task::none();
            }
            let id = session.id.clone();
            Task::perform(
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
