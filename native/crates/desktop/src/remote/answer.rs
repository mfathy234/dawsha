//! Window-thread request handling for the remote phone server.

use super::*;

/// Answers one bridge request on the window thread using the current `App` state.
pub fn answer(app: &mut crate::app::App, envelope: RemoteEnvelope) {
    let RemoteEnvelope { request, reply } = envelope;
    if matches!(request, RemoteRequest::ListSessions) {
        let folders = remote_projects(app);
        let terminals = active_sessions_json(app);
        std::thread::spawn(move || {
            let projects = scanned_projects_json(&folders);
            let _ = reply.send(Ok(RemoteReply::Json(json!({
                "projects": projects,
                "terminals": terminals
            }))));
        });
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
            let deadline = Instant::now() + REQUEST_TIMEOUT;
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
                    deadline: Instant::now() + REQUEST_TIMEOUT,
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
        deadline,
    } = request
    {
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
        RemoteRequest::Snapshot {
            device_id,
            device_name,
            permissions,
        } => {
            let terminals = app.panes.iter().filter(|pane| !pane.ended() && pane.kind.agent().is_some()).take(MAX_SNAPSHOT_SESSIONS).map(|pane| {
                let folder = pane.launch.as_ref().map(|launch| launch.cwd.as_str()).unwrap_or_default();
                json!({"id":pane.snapshot.session.to_string(),"title":pane.name,"agent":remote_agent(pane.kind.agent()),"cols":pane.snapshot.cols,"rows":pane.snapshot.rows,"projectId":project_id(app, folder),"startedAt":pane.launch.as_ref().map(|launch| launch.started_at).unwrap_or(0)})
            }).collect::<Vec<_>>();
            Ok(RemoteReply::Json(
                json!({"device":{"id":device_id,"name":device_name},"permissions":permissions,"terminals":terminals,"projects":projects_json(app)}),
            ))
        }
        RemoteRequest::WriteTerminal { id, input } => {
            match id.parse::<dawsha_core::ids::SessionId>() {
                Ok(session) if input.chars().count() <= 4096 => {
                    let active_agent = app.panes.iter().any(|pane| {
                        pane.snapshot.session == session
                            && pane.kind.agent().is_some()
                            && !pane.ended()
                    });
                    let sent = active_agent
                        && app.link.as_ref().is_some_and(|link| {
                            link.send(&dawsha_core::message::Message::Input {
                                session,
                                bytes: input.into_bytes(),
                            })
                        });
                    if sent {
                        Ok(RemoteReply::Unit)
                    } else {
                        Err("That session is no longer active.".to_owned())
                    }
                }
                _ => Err("That session is no longer active.".to_owned()),
            }
        }
        RemoteRequest::TerminalOutput { id } => {
            let output = id
                .parse::<dawsha_core::ids::SessionId>()
                .ok()
                .and_then(|session| {
                    app.panes.iter().find(|pane| {
                        pane.snapshot.session == session
                            && pane.kind.agent().is_some()
                            && !pane.ended()
                    })
                })
                .map(|pane| {
                    pane.snapshot
                        .lines
                        .join("\n")
                        .chars()
                        .take(MAX_OUTPUT_CHARS)
                        .collect::<String>()
                });
            output
                .map(RemoteReply::Text)
                .ok_or_else(|| "That session is no longer active.".to_owned())
        }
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
        RemoteRequest::ListSessions => {
            let sessions = app.panes.iter().filter(|pane| !pane.ended() && pane.kind.agent().is_some()).take(MAX_SNAPSHOT_SESSIONS).map(|pane| {
                json!({"id":pane.snapshot.session.to_string(),"title":pane.name,"agent":remote_agent(pane.kind.agent()),"cols":pane.snapshot.cols,"rows":pane.snapshot.rows,"projectId":pane.launch.as_ref().and_then(|launch| project_id(app, &launch.cwd)),"startedAt":pane.launch.as_ref().map(|launch| launch.started_at).unwrap_or(0)})
            }).collect::<Vec<_>>();
            Ok(RemoteReply::Json(
                json!({"projects":projects_json(app),"terminals":sessions}),
            ))
        }
        RemoteRequest::StartSession { .. } => {
            Err("The remote session request could not be handled.".to_owned())
        }
        RemoteRequest::StartSessionVerified { .. } => {
            Err("The remote session check could not be handled.".to_owned())
        }
        RemoteRequest::ResizeTerminal { id, cols, rows } => {
            let resized = id
                .parse::<dawsha_core::ids::SessionId>()
                .ok()
                .is_some_and(|session| {
                    app.link.as_ref().is_some_and(|link| {
                        link.send(&dawsha_core::message::Message::Resize {
                            session,
                            cols,
                            rows,
                        })
                    })
                });
            if resized {
                Ok(RemoteReply::Unit)
            } else {
                Err("That session is no longer active.".to_owned())
            }
        }
        RemoteRequest::ReadChat { .. } => {
            Err("The remote chat request could not be handled.".to_owned())
        }
        RemoteRequest::SendChat { id, text } => send_chat(app, &id, &text),
        RemoteRequest::ListApprovals => Ok(RemoteReply::Json(approvals_payload(app))),
        RemoteRequest::ApprovalPermission { id } => {
            approval_permission(app, &id).map(RemoteReply::Text)
        }
        RemoteRequest::AnswerApproval { .. } => {
            Err("The approval request could not be handled.".to_owned())
        }
    };
    let _ = reply.send(result);
}
