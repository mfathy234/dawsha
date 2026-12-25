//! Window-thread request handling for the remote phone server.

use super::*;

/// Answers one bridge request on the window thread using the current `App` state.
pub fn answer(app: &mut crate::app::App, envelope: RemoteEnvelope) {
    if let RemoteRequest::Activity {
        activity,
        device,
        session,
    } = &envelope.request
    {
        activity::record(app, *activity, device.clone(), session.as_deref());
        return;
    }
    let Some(RemoteEnvelope {
        request,
        deadline,
        reply,
    }) = envelope.live(Instant::now())
    else {
        return;
    };
    let allowed = app.remote_permissions.get();
    let starts = matches!(
        request,
        RemoteRequest::StartSession { .. }
            | RemoteRequest::StartSessionVerified { .. }
            | RemoteRequest::StopSession { .. }
    );
    if starts && !allowed.sessions {
        let _ = reply.send(Err(
            "Remote session control is disabled in Dawsha settings.".to_owned(),
        ));
        return;
    }
    if matches!(
        request,
        RemoteRequest::ListSessions | RemoteRequest::Snapshot { .. }
    ) {
        let projects = project_folders(app);
        let mut answer = json!({"terminals": active_sessions_json(app)});
        if let RemoteRequest::Snapshot {
            device_id,
            device_name,
            permissions,
        } = request
        {
            answer["device"] = json!({"id":device_id,"name":device_name});
            answer["permissions"] = permissions;
        }
        let finish = move || {
            answer["projects"] = with_sessions(projects);
            let _ = reply.send(Ok(RemoteReply::Json(answer)));
        };
        if remote_projects(app).is_empty() {
            finish();
        } else {
            std::thread::spawn(finish);
        }
        return;
    }
    if let RemoteRequest::SendChat { id, text } = &request {
        if let Err(message) = send_chat(app, id, text, deadline, &reply) {
            let _ = reply.send(Err(message));
        }
        return;
    }
    if let RemoteRequest::ReadChat { id, version } = &request {
        let log_request = crate::app::remote_chat_request(app, id, version.clone());
        match log_request {
            Ok(request) => {
                std::thread::spawn(move || {
                    let result = chat_payload(SessionHomes::from_env().as_ref(), request);
                    let _ = reply.send(result);
                });
            }
            Err(message) => {
                let _ = reply.send(Err(message));
            }
        }
        return;
    }
    if let RemoteRequest::StartSession { request } = request {
        if let Some(session_id) = request.get("sessionId").and_then(Value::as_str) {
            let project_id = request.get("projectId").and_then(Value::as_str);
            let Some(folder) = project_id.and_then(|id| configured_folder(app, id)) else {
                let _ = reply.send(Err(
                    "That project is not configured for remote sessions.".to_owned()
                ));
                return;
            };
            let Some(bridge) = app.remote_bridge.clone() else {
                let _ = reply.send(Err("The remote session service is unavailable.".to_owned()));
                return;
            };
            let session_id = session_id.to_owned();
            let agent = request
                .get("agent")
                .and_then(Value::as_str)
                .unwrap_or("codex")
                .to_owned();
            std::thread::spawn(move || {
                if Instant::now() >= deadline {
                    let _ = reply.send(Err("The session lookup timed out.".to_owned()));
                    return;
                }
                let available = saved_session_exists(&folder, &agent, &session_id);
                if Instant::now() >= deadline {
                    let _ = reply.send(Err("The session lookup timed out.".to_owned()));
                    return;
                }
                if let Err(message) = bridge.enqueue(
                    RemoteRequest::StartSessionVerified {
                        request,
                        folder,
                        available,
                        deadline,
                    },
                    reply.clone(),
                    deadline,
                ) {
                    let _ = reply.send(Err(message));
                }
            });
            return;
        }
        let result = crate::app::remote_start(app, &request);
        match result {
            Ok((kind, folder)) => {
                app.remote_pending_starts.push(PendingStart {
                    kind,
                    folder,
                    reply,
                    deadline,
                });
                return;
            }
            Err(message) => {
                let _ = reply.send(Err(message));
                return;
            }
        }
    }
    if let RemoteRequest::StartSessionVerified {
        request,
        folder,
        available,
        deadline: looked_up_by,
    } = request
    {
        let deadline = deadline.min(looked_up_by);
        if Instant::now() >= deadline {
            let _ = reply.send(Err("The session lookup timed out.".to_owned()));
            return;
        }
        let result = crate::app::remote_start_verified(app, &request, &folder, available);
        match result {
            Ok((kind, folder)) => {
                app.remote_pending_starts.push(PendingStart {
                    kind,
                    folder,
                    reply,
                    deadline,
                });
            }
            Err(message) => {
                let _ = reply.send(Err(message));
            }
        }
        return;
    }
    if let RemoteRequest::AnswerApproval { request } = request {
        match answer_approval(app, &request, reply.clone()) {
            Ok(Some(response)) => {
                let _ = reply.send(Ok(response));
            }
            Ok(None) => {}
            Err(message) => {
                let _ = reply.send(Err(message));
            }
        }
        return;
    }
    let result = match request {
        RemoteRequest::WriteTerminal { id, input } => {
            write_input(app, &id, &input).map(|()| RemoteReply::Unit)
        }
        RemoteRequest::TerminalOutput { id } => terminal_screen(app, &id)
            .map(RemoteReply::Screen)
            .ok_or_else(|| dawsha_remote::GONE_TERMINAL.to_owned()),
        RemoteRequest::StopSession { id } => {
            let stopped = id
                .parse::<dawsha_core::ids::SessionId>()
                .ok()
                .filter(|session| app.remote_managed_sessions.contains(session))
                .zip(app.link.as_ref())
                .is_some_and(|(session, link)| {
                    link.send(&dawsha_core::message::Message::Kill { session })
                });
            if let Ok(session) = id.parse::<dawsha_core::ids::SessionId>() {
                if stopped {
                    app.remote_managed_sessions.remove(&session);
                }
            }
            Ok(RemoteReply::Bool(stopped))
        }
        // Dawsha 1 accepts the phone's size and keeps the desktop's terminal as it is.
        RemoteRequest::ResizeTerminal { .. } => Ok(RemoteReply::Unit),
        RemoteRequest::ListApprovals => Ok(RemoteReply::Json(approvals_payload(app))),
        RemoteRequest::Orchestrator { request } => {
            orchestrator(app, &request).map(RemoteReply::Json)
        }
        RemoteRequest::ApprovalPermission { id } => {
            approval_permission(app, &id).map(RemoteReply::Text)
        }
        _ => Err("The remote request could not be handled.".to_owned()),
    };
    let _ = reply.send(result);
}

/// The list, or one action left for the next tick to hand to the engine.
fn orchestrator(app: &mut crate::app::App, request: &Value) -> Result<Value, String> {
    if request["do"] == "list" {
        let runs = app.orch_runs().iter().map(AsRef::as_ref);
        return Ok(crate::orch::phone::list(runs));
    }
    let run = request["run"]
        .as_str()
        .and_then(|id| app.orch_run(id))
        .ok_or("That Orchestrator is no longer on the list.")?;
    let action = crate::orch::phone::action(run, request)?;
    if app.orch.phone.len() >= 16 {
        return Err("Dawsha is still busy with the last requests.".to_owned());
    }
    app.orch.phone.push(action);
    Ok(json!({ "ok": true }))
}
