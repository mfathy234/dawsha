//! Bounded remote chat reads and sends.

use super::*;

pub(super) fn send_chat(
    app: &mut crate::app::App,
    id: &str,
    text: &str,
) -> Result<RemoteReply, String> {
    let session = id
        .parse::<dawsha_core::ids::SessionId>()
        .map_err(|_| "Invalid session.".to_owned())?;
    let pane = app
        .panes
        .iter()
        .find(|pane| pane.snapshot.session == session && !pane.ended())
        .ok_or_else(|| "That session is no longer running.".to_owned())?;
    if !matches!(
        pane.kind,
        crate::pane::Kind::Claude | crate::pane::Kind::Codex
    ) {
        return Err("Chat is available for Claude and Codex sessions.".to_owned());
    }
    let mut message = String::new();
    for character in text.chars() {
        if character == '\n' || character == '\r' {
            message.push(' ');
        } else if !character.is_control() {
            message.push(character);
        }
    }
    let message = message.split_whitespace().collect::<Vec<_>>().join(" ");
    if message.is_empty() || message.chars().count() > 4000 {
        return Err("Type a message of 4,000 characters or fewer.".to_owned());
    }
    let Some(agent) = pane.kind.agent() else {
        return Err("Chat is available for Claude and Codex sessions.".to_owned());
    };
    let tail = pane
        .snapshot
        .lines
        .iter()
        .skip(pane.snapshot.lines.len().saturating_sub(24))
        .cloned()
        .collect::<Vec<_>>()
        .join("\n");
    if let Some(reason) = crate::prompt_guard::refusal(
        &pane.name,
        agent,
        pane.ended(),
        pane.activity == Some(dawsha_status::rules::RuleState::Blocked),
        &tail,
    ) {
        return Err(reason);
    }
    let mut bytes = message.into_bytes();
    bytes.push(b'\r');
    let link = app
        .link
        .as_ref()
        .ok_or_else(|| "The session supervisor is unavailable.".to_owned())?;
    if !link.send(&dawsha_core::message::Message::Input { session, bytes }) {
        return Err("The session supervisor is unavailable.".to_owned());
    }
    Ok(RemoteReply::Json(json!({"ok":true})))
}

pub(super) fn chat_payload(
    homes: Option<&SessionHomes>,
    request: LogRequest,
) -> Result<RemoteReply, String> {
    let previous_version = request.version.clone();
    let read = crate::chat_log::read_log(homes, Some(request), None)?;
    let serialized = read
        .turns
        .iter()
        .map(|turn| format!("{}:{}", turn.role, turn.text))
        .collect::<String>();
    let digest = format!("{:x}", sha2::Sha256::digest(serialized.as_bytes()));
    let next_version = digest.chars().take(32).collect::<String>();
    if previous_version.as_deref() == Some(next_version.as_str()) {
        return Ok(RemoteReply::Json(json!({"status":"unchanged"})));
    }
    let mut items = Vec::new();
    for (index, turn) in read.turns.iter().enumerate() {
        let kind = match turn.role.as_str() {
            "user" => "you",
            "assistant" => "say",
            _ => continue,
        };
        let text = turn
            .text
            .chars()
            .filter(|character| !character.is_control() || *character == '\n' || *character == '\t')
            .take(4000)
            .collect::<String>();
        if text.trim().is_empty() {
            continue;
        }
        items.push(json!({"k":kind,"id":format!("{index}"),"text":text}));
    }
    if items.len() > 120 {
        items.drain(..items.len().saturating_sub(120));
    }
    Ok(RemoteReply::Json(
        json!({"status":"ok","version":next_version,"earlier":0,"items":items}),
    ))
}
