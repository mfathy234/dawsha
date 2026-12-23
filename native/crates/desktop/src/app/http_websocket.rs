//! Connects and sends messages for request WebSocket tabs.

use super::http_collections::fresh_id;
use super::*;
use std::sync::Arc;

/// Closes the open socket and forgets a connection still being made.
pub(in crate::app) fn drop_socket(app: &mut crate::app::App) -> Task<crate::app::Msg> {
    app.http.ws_connecting = false;
    app.http.ws_connection_id = None;
    app.http.ws_owner = None;
    app.http.ws_log.clear();
    close_session(app.http.ws_session.take())
}

/// Closes a session nobody listens to any more.
pub(in crate::app) fn close_session(
    session: Option<Arc<dawsha_http::WebSocketSession>>,
) -> Task<crate::app::Msg> {
    match session {
        Some(session) => Task::future(async move {
            let _ = dawsha_http::ws_close(&session).await;
        })
        .discard(),
        None => Task::none(),
    }
}

pub(in crate::app) fn connect_websocket(app: &mut crate::app::App) -> Task<crate::app::Msg> {
    if app.http.ws_connecting {
        return Task::none();
    }
    let Some(request) = crate::app::http_editor::edited_request(&app.http).ok() else {
        app.http.error = Some("The WebSocket request is invalid.".to_owned());
        return Task::none();
    };
    let Some(workspace) = app.http.workspace.as_ref() else {
        return Task::none();
    };
    let environment_id = crate::app::http_run::active_environment(workspace);
    let socket = match dawsha_http::prepare_socket(
        &request,
        workspace,
        app.http.collection_id.as_deref(),
        environment_id.as_deref(),
        &crate::app::http_run::jar(&app.http),
    ) {
        Ok(socket) => socket,
        Err(error) => {
            app.http.error = Some(error);
            return Task::none();
        }
    };
    let dawsha_http::Socket {
        url,
        headers,
        secrets,
        options,
    } = socket;
    let previous = drop_socket(app);
    let id = fresh_id("socket");
    app.http.ws_connecting = true;
    app.http.ws_connection_id = Some(id.clone());
    app.http.ws_owner = app.http.request_tab_id.clone();
    let attempt = id.clone();
    let connect = Task::perform(
        async move {
            let (session, _opened) =
                dawsha_http::ws_connect_with_options(&url, id, &headers, &secrets, options).await?;
            Ok::<_, String>(Arc::new(session))
        },
        move |result| crate::app::Msg::Http(HttpMsg::WebSocketConnected(attempt.clone(), result)),
    );
    Task::batch([previous, connect])
}
