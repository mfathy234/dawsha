//! Approval snapshots, stale-prompt checks and timed answers from a phone.

use super::screen::{send_input, session_tail};
use super::*;
use crate::app::App;
use crate::pane::Pane;
use dawsha_core::ids::SessionId;
use dawsha_remote::approvals::{allow_block, deny_reason, Offer, CHANGED};
use dawsha_remote::prompt_card::{edit_restriction, extract, PromptCard, PromptKind};
use dawsha_remote::GONE_SESSION;

const UNAVAILABLE: &str = "The session supervisor is unavailable.";

/// Milliseconds since 1970.
pub(super) fn now_ms() -> u64 {
    std::time::SystemTime::now()
        .duration_since(std::time::UNIX_EPOCH)
        .ok()
        .and_then(|duration| u64::try_from(duration.as_millis()).ok())
        .unwrap_or(0)
}

/// The prompt on a pane's live screen. A scrolled-back pane shows old text, so it has none.
fn card(pane: &Pane) -> Option<PromptCard> {
    if pane.ended() || pane.offset > 0 {
        return None;
    }
    extract(&session_tail(pane), pane.kind.agent()?)
}

fn pane_of(app: &App, id: &str) -> Result<SessionId, String> {
    let gone = || GONE_SESSION.to_owned();
    let session = id.parse::<SessionId>().map_err(|_| gone())?;
    app.panes
        .iter()
        .any(|pane| pane.snapshot.session == session && !pane.ended())
        .then_some(session)
        .ok_or_else(gone)
}

/// Looks at a session's prompt, so that each appearance gets its own fingerprint.
fn observe(app: &mut App, session: SessionId) -> Option<(PromptCard, Offer)> {
    let card = app
        .panes
        .iter()
        .find(|pane| pane.snapshot.session == session)
        .and_then(card);
    let offer = app
        .remote_approvals
        .observe(&session.to_string(), card.as_ref(), now_ms());
    card.zip(offer)
}

/// Follows prompts as the screen changes, so one that went away and came back counts as new.
pub fn screen_changed(app: &mut App, session: SessionId) {
    if app.remote_access_enabled {
        observe(app, session);
    }
}

fn needed(card: &PromptCard) -> &'static str {
    if card.kind == PromptKind::Other {
        "answers"
    } else {
        "commands"
    }
}

fn holds(app: &App, permission: &str) -> bool {
    let capabilities = app.remote_permissions.get();
    if permission == "commands" {
        capabilities.commands
    } else {
        capabilities.answers
    }
}

pub(super) fn approval_permission(app: &mut App, id: &str) -> Result<String, String> {
    let session = pane_of(app, id)?;
    observe(app, session)
        .map(|(card, _)| needed(&card).to_owned())
        .ok_or_else(|| "That approval changed or was already answered.".to_owned())
}

fn project_of(app: &App, pane: &Pane) -> (Option<String>, String, Option<String>) {
    let folder = pane.launch.as_ref().map(|launch| launch.cwd.clone());
    let known = remote_projects(app);
    let id = folder
        .as_ref()
        .filter(|folder| known.contains(folder))
        .map(|folder| project_id(folder));
    let name = folder
        .as_deref()
        .map(crate::recent::label)
        .filter(|name| !name.is_empty())
        .unwrap_or_else(|| "Current project".to_owned());
    (id, name, folder)
}

fn item(app: &App, session: SessionId, card: &PromptCard, offer: &Offer) -> Option<Value> {
    let pane = app
        .panes
        .iter()
        .find(|pane| pane.snapshot.session == session)?;
    let (project_id, project_name, folder) = project_of(app, pane);
    let allow_config = app.settings.remote.approvals_allow_config_edits;
    let block = allow_block(card, folder.as_deref(), allow_config);
    Some(json!({
        "id": session.to_string(),
        "projectId": project_id,
        "projectName": project_name,
        "agent": pane.kind.agent(),
        "title": format!("{} needs you", pane.name),
        "text": card.text,
        "kind": card.kind.name(),
        "summary": card.summary,
        "fingerprint": offer.fingerprint,
        "since": offer.since,
        "restriction": edit_restriction(card, folder.as_deref()),
        "allowBlock": block,
        "canAllow": block.is_none()
    }))
}

/// Whether the phone should raise a notification for a waiting prompt.
fn notify(app: &App) -> bool {
    let remote = &app.settings.remote;
    let away_needed = u64::from(remote.approvals_away_minutes) * 60;
    remote.approvals_notify
        && (!remote.approvals_only_when_away || dawsha_winsafe::idle_seconds() >= away_needed)
}

pub(super) fn approvals_payload(app: &mut App) -> Value {
    let sessions = app
        .panes
        .iter()
        .filter(|pane| !pane.ended())
        .map(|pane| pane.snapshot.session)
        .collect::<Vec<_>>();
    let mut items = Vec::new();
    for session in sessions {
        if items.len() >= MAX_SNAPSHOT_SESSIONS {
            break;
        }
        if app
            .remote_pending_approval_answers
            .iter()
            .any(|answer| answer.session == session)
        {
            continue;
        }
        let Some((card, offer)) = observe(app, session) else {
            continue;
        };
        items.extend(item(app, session, &card, &offer));
    }
    json!({"items":items,"history":app.remote_approval_history,"notify":notify(app)})
}

pub(super) fn answer_approval(
    app: &mut App,
    request: &Value,
    reply: Sender<Result<RemoteReply, String>>,
) -> Result<Option<RemoteReply>, String> {
    let invalid = || "Invalid approval request.".to_owned();
    let text = |name: &str| request.get(name).and_then(Value::as_str);
    let id = text("id").ok_or_else(invalid)?;
    let fingerprint = text("fingerprint").ok_or_else(invalid)?;
    let allow = request
        .get("allow")
        .and_then(Value::as_bool)
        .ok_or_else(invalid)?;
    let reason = text("reason")
        .map(deny_reason)
        .filter(|reason| !reason.is_empty() && !allow);
    let session = pane_of(app, id)?;
    if app
        .remote_pending_approval_answers
        .iter()
        .any(|answer| answer.session == session)
    {
        return Err("That prompt is already being answered.".to_owned());
    }
    let pane = app
        .panes
        .iter()
        .find(|pane| pane.snapshot.session == session)
        .ok_or_else(|| GONE_SESSION.to_owned())?;
    let shown = card(pane).ok_or_else(|| CHANGED.to_owned())?;
    if !holds(app, needed(&shown)) {
        return Err(
            "Answering this kind of prompt is turned off for phones in Dawsha settings.".to_owned(),
        );
    }
    let (_, project_name, folder) = project_of(app, pane);
    let agent = pane.kind.agent().unwrap_or("agent").to_owned();
    // The signature the reason step compares against, to notice a different prompt.
    let detail = dawsha_status::prompt::parse_permission_detail(&session_tail(pane));
    let allow_config = app.settings.remote.approvals_allow_config_edits;
    app.remote_approvals.take(
        id,
        Some(&shown),
        fingerprint,
        allow.then_some((folder.as_deref(), allow_config)),
        now_ms(),
    )?;
    let device = text("device")
        .unwrap_or("Phone")
        .chars()
        .take(80)
        .collect::<String>();
    let bytes = if allow { vec![b'\r'] } else { vec![0x1b] };
    if app.link.is_none() || !send_input(app, session, bytes) {
        return Err(UNAVAILABLE.to_owned());
    }
    if let Some(reason) = reason {
        app.remote_pending_approval_answers
            .push(PendingApprovalAnswer {
                session,
                original_tail: format!("{}:{}", detail.tool, detail.target),
                reason,
                deadline: Instant::now() + Duration::from_secs(3),
                reason_sent_at: None,
                reply,
                device,
                summary: shown.summary,
                kind: shown.kind.name().to_owned(),
                agent,
                project_name,
            });
        return Ok(None);
    }
    record_approval_answer(
        app,
        ApprovalHistoryDraft {
            summary: &shown.summary,
            kind: shown.kind.name(),
            agent: &agent,
            project_name: &project_name,
            device: &device,
            allowed: allow,
            reason_sent: false,
        },
    );
    Ok(Some(RemoteReply::Json(
        json!({"ok":true,"reasonSent":false}),
    )))
}

struct ApprovalHistoryDraft<'a> {
    summary: &'a str,
    kind: &'a str,
    agent: &'a str,
    project_name: &'a str,
    device: &'a str,
    allowed: bool,
    reason_sent: bool,
}

fn record_approval_answer(app: &mut crate::app::App, draft: ApprovalHistoryDraft<'_>) {
    let time = now_ms();
    app.remote_history_id = app.remote_history_id.saturating_add(1);
    app.remote_approval_history.insert(
        0,
        json!({
            "id": app.remote_history_id.to_string(),
            "time": time,
            "allowed": draft.allowed,
            "summary": draft.summary,
            "kind": draft.kind,
            "agent": draft.agent,
            "projectName": draft.project_name,
            "source": "phone",
            "device": draft.device,
            "reason": draft.reason_sent
        }),
    );
    app.remote_approval_history.truncate(50);
}

/// Advances pending approval reasons without blocking the window thread.
pub fn advance_approval_answers(app: &mut crate::app::App, now: Instant) {
    let pending = std::mem::take(&mut app.remote_pending_approval_answers);
    for mut answer in pending {
        let pane = app
            .panes
            .iter()
            .find(|pane| pane.snapshot.session == answer.session && !pane.ended());
        let Some(pane) = pane else {
            let _ = answer.reply.send(Err(
                "The session ended before the reason could be sent.".to_owned()
            ));
            continue;
        };
        let tail = session_tail(pane);
        let agent = pane.kind.agent();
        let signature = agent.and_then(|agent| {
            dawsha_status::rules::detect_permission_prompt(&tail, agent).then(|| {
                let detail = dawsha_status::prompt::parse_permission_detail(&tail);
                format!("{}:{}", detail.tool, detail.target)
            })
        });
        if answer.reason_sent_at.is_none() {
            if signature.as_deref() == Some(answer.original_tail.as_str()) {
                if now >= answer.deadline {
                    let _ = answer.reply.send(Err(
                        "The approval prompt did not close in time, so the reason was not sent."
                            .to_owned(),
                    ));
                } else {
                    app.remote_pending_approval_answers.push(answer);
                }
                continue;
            }
            if signature.is_some() {
                let _ = answer.reply.send(Err(
                    "A new approval appeared, so the reason was not sent.".to_owned(),
                ));
                continue;
            }
            let permission = if answer.kind == "other" {
                "answers"
            } else {
                "commands"
            };
            if app.link.is_some() && !holds(app, permission) {
                let _ = answer.reply.send(Err(
                    "Phone answers were turned off, so the reason was not sent.".to_owned(),
                ));
                continue;
            }
            let bytes = answer.reason.clone().into_bytes();
            if !send_input(app, answer.session, bytes) {
                let _ = answer.reply.send(Err(
                    "The reason could not be sent to the session supervisor.".to_owned(),
                ));
                continue;
            }
            answer.reason_sent_at = Some(now);
            app.remote_pending_approval_answers.push(answer);
            continue;
        }
        let sent_at = answer.reason_sent_at.unwrap_or(now);
        if now.duration_since(sent_at) < Duration::from_millis(150) {
            app.remote_pending_approval_answers.push(answer);
            continue;
        }
        if signature.is_some() {
            let _ = answer.reply.send(Err(
                "A new approval appeared, so the reason could not be confirmed.".to_owned(),
            ));
            continue;
        }
        if send_input(app, answer.session, vec![b'\r']) {
            record_approval_answer(
                app,
                ApprovalHistoryDraft {
                    summary: &answer.summary,
                    kind: &answer.kind,
                    agent: &answer.agent,
                    project_name: &answer.project_name,
                    device: &answer.device,
                    allowed: false,
                    reason_sent: true,
                },
            );
            let _ = answer
                .reply
                .send(Ok(RemoteReply::Json(json!({"ok":true,"reasonSent":true}))));
        } else {
            let _ = answer.reply.send(Err(
                "The reason could not be confirmed with the session supervisor.".to_owned(),
            ));
        }
    }
}
