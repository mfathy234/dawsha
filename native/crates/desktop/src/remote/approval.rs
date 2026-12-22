//! Approval snapshots, stale-prompt checks and timed answers from a phone.

use super::*;

pub(super) fn approval_permission(app: &crate::app::App, id: &str) -> Result<String, String> {
    let session = id
        .parse::<dawsha_core::ids::SessionId>()
        .map_err(|_| "That approval is no longer available.".to_owned())?;
    let pane = app
        .panes
        .iter()
        .find(|pane| pane.snapshot.session == session && !pane.ended())
        .ok_or_else(|| "That approval is no longer available.".to_owned())?;
    let agent = pane
        .kind
        .agent()
        .ok_or_else(|| "That approval is no longer available.".to_owned())?;
    let tail = pane_tail(pane);
    if dawsha_status::rules::detect_permission_prompt(&tail, agent) {
        let detail = dawsha_status::prompt::parse_permission_detail(&tail);
        let permission = if matches!(detail.tool.as_str(), "Bash" | "Edit" | "Write") {
            "commands"
        } else {
            "answers"
        };
        Ok(permission.to_owned())
    } else {
        Err("That approval changed or was already answered.".to_owned())
    }
}

fn pane_tail(pane: &crate::pane::Pane) -> String {
    pane.snapshot
        .lines
        .iter()
        .skip(pane.snapshot.lines.len().saturating_sub(24))
        .cloned()
        .collect::<Vec<_>>()
        .join("\n")
}

fn approval_fingerprint(tail: &str) -> String {
    let digest = sha2::Sha256::digest(tail.as_bytes());
    digest
        .iter()
        .take(8)
        .map(|byte| format!("{byte:02x}"))
        .collect()
}

fn approval_item(pane: &crate::pane::Pane) -> Option<Value> {
    let agent = pane.kind.agent()?;
    let tail = pane_tail(pane);
    if !dawsha_status::rules::detect_permission_prompt(&tail, agent) {
        return None;
    }
    let detail = dawsha_status::prompt::parse_permission_detail(&tail);
    let kind = match detail.tool.as_str() {
        "Bash" => "command",
        "Edit" | "Write" => "edit",
        _ => "other",
    };
    let summary = if detail.target.trim().is_empty() {
        detail.tool.clone()
    } else {
        detail.target.clone()
    };
    let can_allow = kind == "command"
        && detail.options.iter().any(|option| {
            option.kind == dawsha_status::prompt::PermissionOptionKind::Once
                && option.number == 1
                && tail.lines().any(|line| {
                    line.trim_start_matches([' ', '│', '|']).starts_with("❯ 1.")
                        || line.trim_start_matches([' ', '│', '|']).starts_with("> 1.")
                })
        });
    let project_name = pane
        .launch
        .as_ref()
        .and_then(|launch| std::path::Path::new(&launch.cwd).file_name())
        .and_then(|name| name.to_str())
        .filter(|name| !name.is_empty())
        .unwrap_or("Current project");
    let title = format!("{} needs you", pane.name);
    Some(json!({
        "id": pane.snapshot.session.to_string(),
        "projectId": null,
        "projectName": project_name,
        "agent": remote_agent(Some(agent)),
        "title": title,
        "text": tail.chars().rev().take(1500).collect::<String>().chars().rev().collect::<String>(),
        "kind": kind,
        "summary": summary.chars().take(120).collect::<String>(),
        "fingerprint": approval_fingerprint(&tail),
        "since": pane.launch.as_ref().map(|launch| launch.started_at).unwrap_or(0),
        "restriction": null,
        "allowBlock": if can_allow { Value::Null } else { Value::String("selection".into()) },
        "canAllow": can_allow
    }))
}

pub(super) fn approvals_payload(app: &crate::app::App) -> Value {
    let items = app
        .panes
        .iter()
        .filter(|pane| !pane.ended())
        .filter_map(approval_item)
        .take(MAX_SNAPSHOT_SESSIONS)
        .collect::<Vec<_>>();
    json!({"items":items,"history":app.remote_approval_history.clone(),"notify":false})
}

pub(super) fn answer_approval(
    app: &mut crate::app::App,
    request: &Value,
    reply: Sender<Result<RemoteReply, String>>,
) -> Result<Option<RemoteReply>, String> {
    let id = request
        .get("id")
        .and_then(Value::as_str)
        .ok_or_else(|| "Invalid approval request.".to_owned())?;
    let fingerprint = request
        .get("fingerprint")
        .and_then(Value::as_str)
        .ok_or_else(|| "Invalid approval request.".to_owned())?;
    let allow = request
        .get("allow")
        .and_then(Value::as_bool)
        .ok_or_else(|| "Invalid approval request.".to_owned())?;
    let reason = request
        .get("reason")
        .and_then(Value::as_str)
        .map(sanitize_approval_reason)
        .filter(|reason| !reason.is_empty() && !allow);
    let session = id
        .parse::<dawsha_core::ids::SessionId>()
        .map_err(|_| "That approval is no longer available.".to_owned())?;
    let pane = app
        .panes
        .iter()
        .find(|pane| pane.snapshot.session == session && !pane.ended())
        .ok_or_else(|| "That approval is no longer available.".to_owned())?;
    let tail = pane_tail(pane);
    if approval_item(pane).is_none() || approval_fingerprint(&tail) != fingerprint {
        return Err(
            "That prompt changed or was already answered. Check the list and try again.".into(),
        );
    }
    if allow {
        let item = approval_item(pane).ok_or_else(|| {
            "That prompt changed or was already answered. Check the list and try again.".to_owned()
        })?;
        if item["canAllow"] != true {
            return Err("Choose Allow once on the prompt before answering from the phone.".into());
        }
    }
    let detail = dawsha_status::prompt::parse_permission_detail(&tail);
    let agent = pane
        .kind
        .agent()
        .ok_or_else(|| "That approval is no longer available.".to_owned())?;
    let prompt_signature = format!("{}:{}", detail.tool, detail.target);
    let project_name = pane
        .launch
        .as_ref()
        .and_then(|launch| std::path::Path::new(&launch.cwd).file_name())
        .and_then(|name| name.to_str())
        .unwrap_or("Current project")
        .to_owned();
    let summary = if detail.target.trim().is_empty() {
        detail.tool.clone()
    } else {
        detail.target.clone()
    };
    let device = request
        .get("device")
        .and_then(Value::as_str)
        .unwrap_or("Phone")
        .chars()
        .take(80)
        .collect::<String>();
    let kind = if detail.tool == "Bash" {
        "command"
    } else if detail.tool == "Edit" || detail.tool == "Write" {
        "edit"
    } else {
        "other"
    };
    let agent_name = remote_agent(Some(agent)).unwrap_or("agent").to_owned();
    let bytes = if allow { vec![b'\r'] } else { vec![0x1b] };
    let link = app
        .link
        .as_ref()
        .ok_or_else(|| "The session supervisor is unavailable.".to_owned())?;
    if !link.send(&dawsha_core::message::Message::Input { session, bytes }) {
        return Err("The session supervisor is unavailable.".to_owned());
    }
    if let Some(reason) = reason {
        app.remote_pending_approval_answers
            .push(PendingApprovalAnswer {
                session,
                original_tail: prompt_signature,
                reason,
                deadline: Instant::now() + Duration::from_secs(3),
                reason_sent_at: None,
                reply,
                device,
                summary,
                kind: kind.to_owned(),
                agent: agent_name,
                project_name,
            });
        return Ok(None);
    }
    record_approval_answer(
        app,
        ApprovalHistoryDraft {
            summary: &summary,
            kind,
            agent: &agent_name,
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

fn sanitize_approval_reason(value: &str) -> String {
    value
        .chars()
        .filter(|character| !character.is_control())
        .take(280)
        .collect::<String>()
        .trim()
        .to_owned()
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
    let time = std::time::SystemTime::now()
        .duration_since(std::time::UNIX_EPOCH)
        .map(|duration| duration.as_millis())
        .unwrap_or(0);
    app.remote_approval_history.insert(
        0,
        json!({
            "id": format!("{}", app.remote_approval_history.len().saturating_add(1)),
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
        let tail = pane_tail(pane);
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
            let sent = app.link.as_ref().is_some_and(|link| {
                link.send(&dawsha_core::message::Message::Input {
                    session: answer.session,
                    bytes: answer.reason.clone().into_bytes(),
                })
            });
            if !sent {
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
        let sent = app.link.as_ref().is_some_and(|link| {
            link.send(&dawsha_core::message::Message::Input {
                session: answer.session,
                bytes: vec![b'\r'],
            })
        });
        if sent {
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
