//! The Orchestrator's runs on a phone: reading them, answering a question, and pausing or carrying on. Each holds the
//! permission the same kind of action already needs.

use crate::api::{bad, json_body, refused, valid_id, Answer};
use crate::api_control::permitted;
use crate::server::{error, reply, Context};
use crate::{Activity, GONE_SESSION};
use axum::body::Bytes;
use axum::extract::State;
use axum::http::{HeaderMap, StatusCode};
use serde_json::Value;

const NO_ANSWERS: &str = "Answering questions is turned off for phones in Dawsha settings.";
const NO_SESSIONS: &str = "Remote session control is disabled in Dawsha settings.";
const INVALID: &str = "Invalid request.";

pub(crate) async fn list(State(context): State<Context>, headers: HeaderMap) -> Answer {
    let (_, device) = context.authorized(&headers)?;
    context.rate(&device.id, "runs", 60)?;
    let result = context.call(|state| state.list_runs()).await?;
    let value = result.map_err(|message| error(StatusCode::SERVICE_UNAVAILABLE, &message))?;
    Ok(reply(value))
}

fn text<'a>(body: &'a Value, name: &str, most: usize) -> Option<&'a str> {
    body.get(name)
        .and_then(Value::as_str)
        .filter(|value| !value.is_empty() && value.chars().count() <= most)
}

pub(crate) async fn answer(
    State(context): State<Context>,
    headers: HeaderMap,
    body: Bytes,
) -> Answer {
    let (_, device) = permitted(
        &context,
        &headers,
        ("answers", NO_ANSWERS),
        ("runs-answer", 30),
    )?;
    let body = json_body(&headers, &body)?;
    let named = |name| text(&body, name, 128).is_some_and(valid_id);
    if !named("run") || !named("question") || text(&body, "answer", 2000).is_none() {
        return Err(bad(INVALID));
    }
    let value = context
        .call(move |state| state.answer_question(body))
        .await?
        .map_err(|message| refused(&message, GONE_SESSION))?;
    context.state.record(Activity::Message, &device.name, None);
    Ok(reply(value))
}

pub(crate) async fn pause(
    State(context): State<Context>,
    headers: HeaderMap,
    body: Bytes,
) -> Answer {
    permitted(
        &context,
        &headers,
        ("sessions", NO_SESSIONS),
        ("session-control", 5),
    )?;
    let body = json_body(&headers, &body)?;
    let id = text(&body, "run", 128).filter(|id| valid_id(id));
    let pause = body.get("pause").and_then(Value::as_bool);
    let (Some(id), Some(pause)) = (id, pause) else {
        return Err(bad(INVALID));
    };
    let id = id.to_owned();
    let value = context
        .call(move |state| state.pause_run(&id, pause))
        .await?
        .map_err(|message| refused(&message, GONE_SESSION))?;
    Ok(reply(value))
}
