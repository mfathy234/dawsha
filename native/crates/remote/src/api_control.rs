//! What changes something on the computer: typed input, sessions and permission prompts.

use crate::api::{bad, json_body, refused, valid_id, Answer};
use crate::server::{error, reply, Context};
use crate::{Activity, GONE_SESSION, GONE_TERMINAL};
use axum::body::Bytes;
use axum::extract::State;
use axum::http::{HeaderMap, StatusCode};
use axum::response::Response;
use serde_json::{json, Value};

const NO_MESSAGES: &str = "Sending messages is turned off for phones in Dawsha settings.";
const NO_SESSIONS: &str = "Remote session control is disabled in Dawsha settings.";
const NO_APPROVALS: &str = "Answering permission prompts is turned off in Dawsha settings.";
const NO_ANSWERS: &str = "Answering questions is turned off for phones in Dawsha settings.";
const KIND_OFF: &str = "Answering this kind of prompt is turned off for phones in Dawsha settings.";

fn forbidden(message: &str) -> Response {
    error(StatusCode::FORBIDDEN, message)
}

/// The body and device of a request that holds `permission` and is within its limit.
fn permitted(
    context: &Context,
    headers: &HeaderMap,
    (permission, off): (&str, &str),
    (operation, limit): (&'static str, u16),
) -> Result<(String, crate::Device), Response> {
    let (token, device) = context.authorized(headers)?;
    if !context.auth.can(&token, permission) {
        return Err(forbidden(off));
    }
    context.rate(&device.id, operation, limit)?;
    Ok((token, device))
}

fn session_id(body: &Value) -> Option<String> {
    body.get("id")
        .and_then(Value::as_str)
        .filter(|id| valid_id(id))
        .map(str::to_owned)
}

pub(crate) async fn input(
    State(context): State<Context>,
    headers: HeaderMap,
    body: Bytes,
) -> Answer {
    let (_, device) = permitted(
        &context,
        &headers,
        ("messages", NO_MESSAGES),
        ("terminal-control", 600),
    )?;
    let body = json_body(&headers, &body)?;
    let data = body.get("data").and_then(Value::as_str);
    let (Some(id), Some(data)) = (session_id(&body), data) else {
        return Err(bad("Invalid terminal request."));
    };
    if data.chars().count() > 4096 {
        return Err(bad("Invalid terminal request."));
    }
    let activity = if data.contains(['\r', '\n']) {
        Some(Activity::Message)
    } else if data == "\u{3}" {
        Some(Activity::Interrupt)
    } else {
        None
    };
    let (session, data) = (id.clone(), data.to_owned());
    let result = context
        .call(move |state| state.write_terminal(&session, &data))
        .await?;
    match result {
        Ok(()) => {
            if let Some(activity) = activity {
                context.state.record(activity, &device.name, Some(&id));
            }
            Ok(reply(json!({"ok":true})))
        }
        Err(message) => {
            context
                .state
                .record(Activity::Blocked, &device.name, Some(&id));
            Err(refused(&message, GONE_TERMINAL))
        }
    }
}

pub(crate) async fn resize(
    State(context): State<Context>,
    headers: HeaderMap,
    body: Bytes,
) -> Answer {
    permitted(
        &context,
        &headers,
        ("messages", NO_MESSAGES),
        ("terminal-control", 600),
    )?;
    let body = json_body(&headers, &body)?;
    let size = |name: &str, low: u64, high: u64| {
        body.get(name)
            .and_then(Value::as_u64)
            .filter(|value| (low..=high).contains(value))
            .and_then(|value| u16::try_from(value).ok())
    };
    let (Some(id), Some(cols), Some(rows)) = (
        session_id(&body),
        size("cols", 2, 400),
        size("rows", 1, 200),
    ) else {
        return Err(bad("Invalid terminal size."));
    };
    let result = context
        .call(move |state| state.resize_terminal(&id, cols, rows))
        .await?;
    result
        .map(|()| reply(json!({"ok":true})))
        .map_err(|message| error(StatusCode::NOT_FOUND, &message))
}

pub(crate) async fn start(
    State(context): State<Context>,
    headers: HeaderMap,
    body: Bytes,
) -> Answer {
    let (_, device) = permitted(
        &context,
        &headers,
        ("sessions", NO_SESSIONS),
        ("session-control", 5),
    )?;
    let body = json_body(&headers, &body)?;
    let result = context.call(move |state| state.start_session(body)).await?;
    let value = result.map_err(|message| bad(&message))?;
    let id = value.get("id").and_then(Value::as_str);
    context
        .state
        .record(Activity::SessionStarted, &device.name, id);
    Ok(reply(value))
}

pub(crate) async fn stop(
    State(context): State<Context>,
    headers: HeaderMap,
    body: Bytes,
) -> Answer {
    let (_, device) = permitted(
        &context,
        &headers,
        ("sessions", NO_SESSIONS),
        ("session-control", 5),
    )?;
    let body = json_body(&headers, &body)?;
    let id = session_id(&body).ok_or_else(|| bad("Invalid session request."))?;
    context
        .state
        .record(Activity::SessionStopped, &device.name, Some(&id));
    if context.call(move |state| state.stop_session(&id)).await? {
        Ok(reply(json!({"ok":true})))
    } else {
        Err(error(
            StatusCode::NOT_FOUND,
            "That remote session is no longer active.",
        ))
    }
}

/// Drops the prompts a device may not answer.
pub(crate) fn visible(mut payload: Value, commands: bool, answers: bool) -> Value {
    if let Some(items) = payload.get_mut("items").and_then(Value::as_array_mut) {
        items.retain(|item| match item.get("kind").and_then(Value::as_str) {
            Some("other") => answers,
            Some("command" | "edit") => commands,
            _ => false,
        });
    }
    payload
}

pub(crate) async fn approvals(State(context): State<Context>, headers: HeaderMap) -> Answer {
    let (token, _) = permitted(
        &context,
        &headers,
        ("approvals", NO_APPROVALS),
        ("approvals", 120),
    )?;
    let result = context.call(|state| state.list_approvals()).await?;
    let payload = result.map_err(|message| error(StatusCode::SERVICE_UNAVAILABLE, &message))?;
    Ok(reply(visible(
        payload,
        context.auth.can(&token, "commands"),
        context.auth.can(&token, "answers"),
    )))
}

fn valid_answer(body: &Value) -> bool {
    body.as_object().is_some_and(|object| {
        object
            .keys()
            .all(|key| matches!(key.as_str(), "id" | "fingerprint" | "allow" | "reason"))
            && object
                .get("fingerprint")
                .and_then(Value::as_str)
                .is_some_and(|value| {
                    value.len() == 16
                        && value
                            .bytes()
                            .all(|b| matches!(b, b'0'..=b'9' | b'a'..=b'f'))
                })
            && object.get("allow").is_some_and(Value::is_boolean)
            && object.get("reason").is_none_or(|value| {
                value
                    .as_str()
                    .is_some_and(|reason| reason.chars().count() <= 600)
            })
    })
}

pub(crate) async fn answer(
    State(context): State<Context>,
    headers: HeaderMap,
    body: Bytes,
) -> Answer {
    let (token, device) = permitted(
        &context,
        &headers,
        ("approvals", NO_APPROVALS),
        ("approvals-answer", 60),
    )?;
    let mut body = json_body(&headers, &body)?;
    let id = session_id(&body)
        .filter(|_| valid_answer(&body))
        .ok_or_else(|| bad("Invalid approval request."))?;
    let session = id.clone();
    let needed = context
        .call(move |state| state.approval_permission(&session))
        .await?
        .map_err(|message| refused(&message, GONE_SESSION))?;
    if !context.auth.can(&token, &needed) {
        return Err(forbidden(KIND_OFF));
    }
    let allow = body.get("allow").and_then(Value::as_bool) == Some(true);
    if let Some(object) = body.as_object_mut() {
        object.insert("device".to_owned(), Value::String(device.name.clone()));
    }
    let value = context
        .call(move |state| state.answer_approval(body))
        .await?
        .map_err(|message| refused(&message, GONE_SESSION))?;
    let activity = if allow {
        Activity::Approved
    } else {
        Activity::Denied
    };
    context.state.record(activity, &device.name, Some(&id));
    Ok(reply(value))
}

pub(crate) async fn orchestrator(State(context): State<Context>, headers: HeaderMap) -> Answer {
    let (_, device) = context.authorized(&headers)?;
    context.rate(&device.id, "orchestrator", 60)?;
    let result = context
        .call(|state| state.orchestrator(json!({"do":"list"})))
        .await?;
    result
        .map(reply)
        .map_err(|message| error(StatusCode::SERVICE_UNAVAILABLE, &message))
}

/// Answering needs the answers permission; pausing and going on need session control.
pub(crate) async fn orchestrator_do(
    State(context): State<Context>,
    headers: HeaderMap,
    body: Bytes,
) -> Answer {
    let body = json_body(&headers, &body)?;
    let needs = match body.get("do").and_then(Value::as_str) {
        Some("answer") => ("answers", NO_ANSWERS),
        Some("pause" | "resume") => ("sessions", NO_SESSIONS),
        _ => return Err(bad("Invalid Orchestrator request.")),
    };
    permitted(&context, &headers, needs, ("orchestrator-do", 20))?;
    let result = context.call(move |state| state.orchestrator(body)).await?;
    result
        .map(reply)
        .map_err(|message| error(StatusCode::CONFLICT, &message))
}
