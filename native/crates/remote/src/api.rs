//! Pairing, the workspace state and chat.

use crate::server::{error, reply, Context};
use crate::{Activity, GONE_SESSION};
use axum::body::Bytes;
use axum::extract::State;
use axum::http::{header, HeaderMap, HeaderValue, StatusCode, Uri};
use axum::response::Response;
use serde_json::{json, Value};

pub(crate) type Answer = Result<Response, Response>;

const READ_ONLY: &str = "Read only. Turn on “Terminal input” for this browser in Dawsha's Settings › Remote Access to send messages.";

pub(crate) fn json_body(headers: &HeaderMap, body: &Bytes) -> Result<Value, Response> {
    let json_type = headers
        .get(header::CONTENT_TYPE)
        .and_then(|value| value.to_str().ok())
        .is_some_and(|value| value.starts_with("application/json"));
    if !json_type {
        return Err(error(
            StatusCode::UNSUPPORTED_MEDIA_TYPE,
            "Send a JSON request.",
        ));
    }
    serde_json::from_slice(body).map_err(|_| error(StatusCode::BAD_REQUEST, "Invalid JSON."))
}

pub(crate) fn valid_id(id: &str) -> bool {
    !id.is_empty()
        && id.len() <= 128
        && id
            .bytes()
            .all(|byte| byte.is_ascii_alphanumeric() || byte == b'_' || byte == b'-')
}

pub(crate) fn bad(message: &str) -> Response {
    error(StatusCode::BAD_REQUEST, message)
}

/// The window's refusal: a session that has gone is 404, anything else is a conflict.
pub(crate) fn refused(message: &str, gone: &str) -> Response {
    let status = if message == gone {
        StatusCode::NOT_FOUND
    } else {
        StatusCode::CONFLICT
    };
    error(status, message)
}

pub(crate) async fn pair(
    State(context): State<Context>,
    headers: HeaderMap,
    body: Bytes,
) -> Answer {
    let body = json_body(&headers, &body)?;
    let field = |name: &str| body.get(name).and_then(Value::as_str);
    let (Some(code), Some(name)) = (field("code"), field("deviceName")) else {
        return Err(bad("Invalid pairing request."));
    };
    if code.chars().count() > 12 || name.chars().count() > 80 {
        return Err(bad("Invalid pairing request."));
    }
    let paired = context
        .auth
        .pair(code, name)
        .map_err(|message| error(StatusCode::UNAUTHORIZED, &message))?;
    let cookie = format!(
        "dawsha_remote={}; Path=/dawsha; Max-Age=2592000; HttpOnly; Secure; SameSite=Strict",
        paired.token
    );
    context
        .state
        .record(Activity::Paired, &paired.device.name, None);
    let mut response = reply(json!({"deviceId": paired.device.id}));
    if let Ok(value) = HeaderValue::from_str(&cookie) {
        response.headers_mut().insert(header::SET_COOKIE, value);
    }
    Ok(response)
}

pub(crate) async fn logout(State(context): State<Context>, headers: HeaderMap) -> Answer {
    let (_, device) = context.authorized(&headers)?;
    if !context.auth.revoke(&device.id) {
        return Err(error(
            StatusCode::INTERNAL_SERVER_ERROR,
            "This device could not be signed out. Try again.",
        ));
    }
    let mut response = reply(json!({"ok":true}));
    response.headers_mut().insert(
        header::SET_COOKIE,
        HeaderValue::from_static(
            "dawsha_remote=; Path=/dawsha; Max-Age=0; HttpOnly; Secure; SameSite=Strict",
        ),
    );
    Ok(response)
}

pub(crate) async fn snapshot(State(context): State<Context>, headers: HeaderMap) -> Answer {
    let (token, device) = context.authorized(&headers)?;
    context.rate(&device.id, "state", 40)?;
    let can = |permission| context.auth.can(&token, permission);
    let permissions = json!({
        "read": true,
        "terminalInput": can("messages"),
        "sessionControl": can("sessions"),
        "approvals": can("approvals"),
        "commands": can("commands"),
        "answers": can("answers"),
        "fullOutput": can("fullOutput"),
    });
    let value = context
        .call(move |state| state.snapshot(&device.id, &device.name, permissions))
        .await?;
    Ok(reply(value))
}

pub(crate) async fn read_chat(
    State(context): State<Context>,
    headers: HeaderMap,
    uri: Uri,
) -> Answer {
    let (_, device) = context.authorized(&headers)?;
    context.rate(&device.id, "chat", 150)?;
    let query = uri.query().unwrap_or_default();
    let value = |key: &str| {
        query.split('&').find_map(|part| {
            let (name, value) = part.split_once('=')?;
            (name == key).then(|| value.replace('+', " "))
        })
    };
    let Some(id) = value("id").filter(|id| valid_id(id)) else {
        return Err(bad("Invalid session."));
    };
    let version = value("version").filter(|item| item.len() <= 256);
    let result = context
        .call(move |state| state.read_chat(&id, version.as_deref()))
        .await?;
    result
        .map(reply)
        .map_err(|message| error(StatusCode::NOT_FOUND, &message))
}

pub(crate) async fn send_chat(
    State(context): State<Context>,
    headers: HeaderMap,
    body: Bytes,
) -> Answer {
    let (token, device) = context.authorized(&headers)?;
    if !context.auth.can(&token, "messages") {
        return Err(error(StatusCode::FORBIDDEN, READ_ONLY));
    }
    context.rate(&device.id, "chat-send", 20)?;
    let body = json_body(&headers, &body)?;
    let field = |name: &str| body.get(name).and_then(Value::as_str).map(str::to_owned);
    let only_known = body
        .as_object()
        .is_some_and(|object| object.keys().all(|key| key == "id" || key == "text"));
    let (Some(id), Some(text), true) = (field("id"), field("text"), only_known) else {
        return Err(bad("Invalid chat message."));
    };
    if !valid_id(&id) {
        return Err(bad("Invalid chat message."));
    }
    let session = id.clone();
    let result = context
        .call(move |state| state.send_chat(&session, &text))
        .await?;
    let activity = if result.is_ok() {
        Activity::Message
    } else {
        Activity::Blocked
    };
    context.state.record(activity, &device.name, Some(&id));
    result
        .map(reply)
        .map_err(|message| refused(&message, GONE_SESSION))
}
