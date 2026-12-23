//! Connects and sends messages for request WebSocket tabs, one socket per tab.

use super::http_collections::fresh_id;
use super::*;
use std::sync::Arc;

/// The socket of one request tab and what was said over it.
#[derive(Default)]
pub struct Socket {
    /// The id of the connection, or of the attempt still being made.
    pub connection: Option<String>,
    pub session: Option<Arc<dawsha_http::WebSocketSession>>,
    pub connecting: bool,
    /// Text currently entered in the composer.
    pub message: String,
    /// Timestamped event log.
    pub log: Vec<Value>,
}

/// Closes the socket of this tab and forgets it, with a connection still being made.
pub(in crate::app) fn drop_socket(app: &mut crate::app::App, tab: &str) -> Task<crate::app::Msg> {
    close_session(
        app.http
            .sockets
            .remove(tab)
            .and_then(|socket| socket.session),
    )
}

/// Closes every socket, when the project is left.
pub(in crate::app) fn drop_all(app: &mut crate::app::App) -> Task<crate::app::Msg> {
    Task::batch(
        std::mem::take(&mut app.http.sockets)
            .into_values()
            .map(|socket| close_session(socket.session)),
    )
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

/// The socket whose connection or attempt has this id.
pub(super) fn socket_of<'a>(app: &'a mut crate::app::App, id: &str) -> Option<&'a mut Socket> {
    app.http
        .sockets
        .values_mut()
        .find(|socket| socket.connection.as_deref() == Some(id))
}

/// The socket of the tab on screen.
pub(super) fn active(app: &mut crate::app::App) -> Option<&mut Socket> {
    let tab = app.http.request_tab_id.as_deref()?;
    app.http.sockets.get_mut(tab)
}

pub(in crate::app) fn connect_websocket(app: &mut crate::app::App) -> Task<crate::app::Msg> {
    let Some(tab) = app.http.request_tab_id.clone() else {
        return Task::none();
    };
    if app
        .http
        .sockets
        .get(&tab)
        .is_some_and(|socket| socket.connecting)
    {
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
    let prepared = match dawsha_http::prepare_socket(
        &request,
        workspace,
        app.http.collection_id.as_deref(),
        environment_id.as_deref(),
        &crate::app::http_run::jar(&app.http),
    ) {
        Ok(prepared) => prepared,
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
    } = prepared;
    let id = fresh_id("socket");
    let socket = app.http.sockets.entry(tab).or_default();
    let previous = close_session(socket.session.take());
    socket.connecting = true;
    socket.connection = Some(id.clone());
    let attempt = id.clone();
    let connect = crate::work::perform(
        async move {
            let (session, _opened) =
                dawsha_http::ws_connect_with_options(&url, id, &headers, &secrets, options).await?;
            Ok::<_, String>(Arc::new(session))
        },
        move |result| crate::app::Msg::Http(HttpMsg::WebSocketConnected(attempt.clone(), result)),
    );
    Task::batch([previous, connect])
}
