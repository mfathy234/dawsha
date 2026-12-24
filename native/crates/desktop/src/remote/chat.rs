//! Bounded remote chat reads and sends.

use super::screen::send_input;
use super::*;
use crate::app::App;
use dawsha_core::ids::SessionId;
use dawsha_remote::GONE_SESSION;

const UNREACHABLE: &str = "The session supervisor is unavailable.";

/// The session's pane, when text may be typed into it right now.
fn ready_pane(app: &App, session: SessionId) -> Result<&crate::pane::Pane, String> {
    let pane = app
        .panes
        .iter()
        .find(|pane| pane.snapshot.session == session && !pane.ended())
        .ok_or_else(|| GONE_SESSION.to_owned())?;
    if !matches!(
        pane.kind,
        crate::pane::Kind::Claude | crate::pane::Kind::Codex
    ) {
        return Err("Chat is available for Claude and Codex sessions.".to_owned());
    }
    if !app.remote_permissions.get().messages {
        return Err("Sending messages is turned off for phones in Dawsha settings.".to_owned());
    }
    if pane.offset > 0 {
        return Err(format!(
            "{} is scrolled back on the computer; its screen cannot be checked",
            pane.name
        ));
    }
    let refusal = crate::prompt_guard::refusal(
        &pane.name,
        pane.kind.agent().unwrap_or_default(),
        false,
        pane.activity == Some(dawsha_status::rules::RuleState::Blocked),
        &screen::session_tail(pane),
    );
    match refusal {
        Some(reason) => Err(reason),
        None => Ok(pane),
    }
}

fn flatten(text: &str) -> String {
    text.split(['\r', '\n'])
        .map(|line| {
            line.chars()
                .filter(|c| !c.is_control())
                .collect::<String>()
                .trim()
                .to_owned()
        })
        .filter(|line| !line.is_empty())
        .collect::<Vec<_>>()
        .join(" ")
}

/// Types the message now and queues the Enter that sends it.
pub(super) fn send_chat(
    app: &mut App,
    id: &str,
    text: &str,
    deadline: Instant,
    reply: &Sender<Result<RemoteReply, String>>,
) -> Result<(), String> {
    let session = id
        .parse::<SessionId>()
        .map_err(|_| "Invalid session.".to_owned())?;
    let message = flatten(text);
    if message.is_empty() {
        return Err("Type a message first.".to_owned());
    }
    if message.chars().count() > 4000 {
        return Err("Messages can be up to 4000 characters.".to_owned());
    }
    let pane = ready_pane(app, session)?;
    let delay = crate::chat::submit_delay(pane.kind);
    if !send_input(app, session, message.into_bytes()) {
        return Err(UNREACHABLE.to_owned());
    }
    app.remote_pending_chat.push(PendingChatSend {
        session,
        at: Instant::now() + delay,
        deadline,
        reply: reply.clone(),
    });
    Ok(())
}

const START_WAIT: Duration = Duration::from_secs(5);

/// Says in this window that an agent stayed idle after a phone's message.
fn watch_starts(app: &mut App, now: Instant) {
    let watched = std::mem::take(&mut app.remote_prompt_watch);
    for (session, due) in watched {
        let Some(pane) = app
            .panes
            .iter()
            .find(|pane| pane.snapshot.session == session && !pane.ended())
        else {
            continue;
        };
        if matches!(
            pane.activity,
            Some(
                dawsha_status::rules::RuleState::Working | dawsha_status::rules::RuleState::Blocked
            )
        ) {
            continue;
        }
        if now < due {
            app.remote_prompt_watch.push((session, due));
        } else if app.settings.agent_status.prompt_start_notice {
            app.status = format!("{} did not start; check the pane", pane.name);
        }
    }
}

/// Presses Enter for messages whose pause is over, after checking the session again.
pub fn advance_chat_sends(app: &mut App, now: Instant) {
    let (due, later): (Vec<_>, Vec<_>) = std::mem::take(&mut app.remote_pending_chat)
        .into_iter()
        .partition(|send| send.at <= now);
    app.remote_pending_chat = later;
    watch_starts(app, now);
    for send in due {
        let result = if now >= send.deadline {
            Err(NO_ANSWER.to_owned())
        } else {
            let ready = ready_pane(app, send.session).map(|_| ());
            if let Err(reason) = &ready {
                app.status.clone_from(reason);
            }
            ready.and_then(|()| {
                send_input(app, send.session, crate::chat::SUBMIT.to_vec())
                    .then(|| RemoteReply::Json(json!({"ok":true})))
                    .ok_or_else(|| UNREACHABLE.to_owned())
            })
        };
        if result.is_ok() {
            app.remote_prompt_watch
                .retain(|(session, _)| *session != send.session);
            app.remote_prompt_watch
                .push((send.session, now + START_WAIT));
        }
        let _ = send.reply.send(result);
    }
}

pub(super) fn chat_payload(
    homes: Option<&SessionHomes>,
    request: LogRequest,
) -> Result<RemoteReply, String> {
    use sha2::Digest;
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
