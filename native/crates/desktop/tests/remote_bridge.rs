//! Tests for the bounded request and reply bridge used by remote access.

use dawsha_core::{ids::SessionId, snapshot::Snapshot};
use dawsha_desktop::{
    app::App,
    pane::{Kind, Pane},
    remote::{self, PendingApprovalAnswer, PendingStart, RemoteBridge, RemoteReply, RemoteRequest},
};
use std::sync::mpsc;
use std::time::Duration;

/// Turns every phone permission on, as the person would in Settings.
fn allow_phones(app: &App) {
    app.remote_permissions.set(dawsha_remote::Capabilities {
        commands: true,
        answers: true,
        messages: true,
        sessions: true,
        full_output: true,
    });
}

#[test]
fn bridge_reports_timeout_without_a_window_reply() {
    let (bridge, receiver) = RemoteBridge::with_timeout(Duration::from_millis(10));
    let result = bridge.request(RemoteRequest::Snapshot {
        device_id: "device".into(),
        device_name: "Phone".into(),
        permissions: serde_json::json!({"read": true}),
    });
    assert_eq!(
        result,
        Err("The Dawsha window did not answer the remote request.".into())
    );
    drop(receiver);
}

#[test]
fn bridge_reports_closed_window_without_waiting() {
    let (bridge, receiver) = RemoteBridge::with_timeout(Duration::from_secs(2));
    drop(receiver);
    let result = bridge.request(RemoteRequest::TerminalOutput {
        id: "session".into(),
    });
    assert_eq!(result, Err("The Dawsha window is unavailable.".into()));
}

#[test]
fn requests_carry_a_typed_reply_sender() {
    let (bridge, receiver) = RemoteBridge::with_timeout(Duration::from_secs(1));
    let worker = std::thread::spawn(move || {
        let request = receiver.recv().expect("bridge request");
        match request.request {
            RemoteRequest::TerminalOutput { id } => assert_eq!(id, "session"),
            _ => panic!("unexpected request"),
        }
        let _ = request.reply.send(Ok(RemoteReply::Text("مرحبا".into())));
    });
    assert_eq!(
        bridge.request(RemoteRequest::TerminalOutput {
            id: "session".into()
        }),
        Ok(RemoteReply::Text("مرحبا".into()))
    );
    assert!(worker.join().is_ok());
}

#[test]
fn window_answers_a_bounded_snapshot_with_arabic_device_text() {
    let (bridge, receiver) = RemoteBridge::new();
    let worker = std::thread::spawn(move || {
        bridge.request(RemoteRequest::Snapshot {
            device_id: "device".into(),
            device_name: "هاتف".into(),
            permissions: serde_json::json!({"read": true}),
        })
    });
    let envelope = receiver
        .recv()
        .unwrap_or_else(|_| panic!("window receives request"));
    let mut app = App::new(
        None,
        String::new(),
        dawsha_desktop::settings::Settings::default(),
    );
    for id in 1..=140 {
        let snapshot = Snapshot::blank(SessionId(id), 1, 80, 24);
        app.panes.push(Pane::new(snapshot, Kind::Codex));
    }
    remote::answer(&mut app, envelope);
    let Ok(Ok(RemoteReply::Json(value))) = worker.join() else {
        panic!("window replies with a snapshot")
    };
    assert_eq!(value["device"]["name"], "هاتف");
    assert_eq!(value["terminals"][0]["id"], "s-0000000000000001");
    assert_eq!(value["terminals"].as_array().map(Vec::len), Some(128));
}

#[test]
fn window_lists_live_permission_prompts_for_remote_approvals() {
    let mut app = App::new(
        None,
        String::new(),
        dawsha_desktop::settings::Settings::default(),
    );
    let mut snapshot = Snapshot::blank(SessionId(7), 1, 80, 24);
    snapshot.lines = vec![
        "Bash command".into(),
        "cargo test -q".into(),
        "Do you want to proceed?".into(),
        "❯ 1. Yes".into(),
        "  2. No".into(),
    ];
    app.panes.push(Pane::new(snapshot, Kind::Codex));
    let (bridge, receiver) = RemoteBridge::new();
    let worker = std::thread::spawn(move || bridge.request(RemoteRequest::ListApprovals));
    let envelope = receiver
        .recv()
        .unwrap_or_else(|_| panic!("window receives approval list request"));
    remote::answer(&mut app, envelope);
    let Ok(Ok(RemoteReply::Json(value))) = worker.join() else {
        panic!("window replies with approval list")
    };
    assert_eq!(value["items"].as_array().map(Vec::len), Some(1));
    assert_eq!(value["items"][0]["id"], "s-0000000000000007");
    assert_eq!(value["items"][0]["kind"], "command");
    assert_eq!(value["items"][0]["summary"], "cargo test -q");
    assert_eq!(value["items"][0]["canAllow"], true);
}

#[test]
fn window_classifies_unrecognized_permission_prompts_as_answers() {
    let mut app = App::new(
        None,
        String::new(),
        dawsha_desktop::settings::Settings::default(),
    );
    let mut snapshot = Snapshot::blank(SessionId(11), 1, 80, 24);
    snapshot.lines = vec![
        "Would you like to answer this question?".into(),
        "❯ 1. Yes".into(),
        "  2. No".into(),
    ];
    app.panes.push(Pane::new(snapshot, Kind::Codex));
    let (bridge, receiver) = RemoteBridge::new();
    let worker = std::thread::spawn(move || {
        bridge.request(RemoteRequest::ApprovalPermission {
            id: "s-000000000000000b".into(),
        })
    });
    let envelope = receiver
        .recv()
        .unwrap_or_else(|_| panic!("window receives approval permission request"));
    remote::answer(&mut app, envelope);
    assert_eq!(
        worker.join().ok(),
        Some(Ok(RemoteReply::Text("answers".into())))
    );
}

#[test]
fn window_refuses_an_answer_for_a_changed_approval_fingerprint() {
    let mut app = App::new(
        None,
        String::new(),
        dawsha_desktop::settings::Settings::default(),
    );
    allow_phones(&app);
    let mut snapshot = Snapshot::blank(SessionId(8), 1, 80, 24);
    snapshot.lines = vec![
        "Bash command".into(),
        "cargo test -q".into(),
        "Do you want to proceed?".into(),
        "❯ 1. Yes".into(),
        "  2. No".into(),
    ];
    app.panes.push(Pane::new(snapshot, Kind::Codex));
    let (bridge, receiver) = RemoteBridge::new();
    let request = serde_json::json!({
        "id":"s-0000000000000008",
        "fingerprint":"0000000000000000",
        "allow":true
    });
    let worker =
        std::thread::spawn(move || bridge.request(RemoteRequest::AnswerApproval { request }));
    let envelope = receiver
        .recv()
        .unwrap_or_else(|_| panic!("window receives approval answer"));
    remote::answer(&mut app, envelope);
    assert_eq!(
        worker.join().ok(),
        Some(Err(
            "That prompt changed or was already answered. Check the list and try again.".into()
        ))
    );
}

#[test]
fn approval_reason_times_out_when_the_original_prompt_does_not_clear() {
    let mut app = App::new(
        None,
        String::new(),
        dawsha_desktop::settings::Settings::default(),
    );
    let mut snapshot = Snapshot::blank(SessionId(9), 1, 80, 24);
    snapshot.lines = vec![
        "Bash command".into(),
        "cargo test -q".into(),
        "Do you want to proceed?".into(),
        "❯ 1. Yes".into(),
        "  2. No".into(),
    ];
    app.panes.push(Pane::new(snapshot, Kind::Codex));
    let (reply, response) = mpsc::channel();
    app.remote_pending_approval_answers
        .push(PendingApprovalAnswer {
            session: SessionId(9),
            original_tail: "Bash:cargo test -q".into(),
            reason: "Please review first".into(),
            deadline: std::time::Instant::now() - Duration::from_millis(1),
            reason_sent_at: None,
            reply,
            device: "Phone".into(),
            summary: "cargo test -q".into(),
            kind: "command".into(),
            agent: "codex".into(),
            project_name: "Current project".into(),
        });
    remote::advance_approval_answers(&mut app, std::time::Instant::now());
    assert_eq!(
        response.recv().ok(),
        Some(Err(
            "The approval prompt did not close in time, so the reason was not sent.".into()
        ))
    );
    assert!(app.remote_pending_approval_answers.is_empty());
}

#[test]
fn approval_reason_reports_a_closed_window_without_waiting() {
    let mut app = App::new(
        None,
        String::new(),
        dawsha_desktop::settings::Settings::default(),
    );
    let mut snapshot = Snapshot::blank(SessionId(10), 1, 80, 24);
    snapshot.lines = vec!["The command was denied.".into()];
    app.panes.push(Pane::new(snapshot, Kind::Codex));
    let (reply, response) = mpsc::channel();
    app.remote_pending_approval_answers
        .push(PendingApprovalAnswer {
            session: SessionId(10),
            original_tail: "Bash:cargo test -q".into(),
            reason: "Please review first".into(),
            deadline: std::time::Instant::now() + Duration::from_secs(1),
            reason_sent_at: None,
            reply,
            device: "Phone".into(),
            summary: "cargo test -q".into(),
            kind: "command".into(),
            agent: "codex".into(),
            project_name: "Current project".into(),
        });
    remote::advance_approval_answers(&mut app, std::time::Instant::now());
    assert_eq!(
        response.recv().ok(),
        Some(Err(
            "The reason could not be sent to the session supervisor.".into()
        ))
    );
    assert!(app.remote_pending_approval_answers.is_empty());
}

#[test]
fn remote_access_is_off_by_default_and_settings_actions_reach_the_worker() {
    let mut app = App::new(
        None,
        String::new(),
        dawsha_desktop::settings::Settings::default(),
    );
    assert!(!app.remote_access_enabled);
    let (sender, receiver) = mpsc::channel();
    app.remote_command_sender = Some(sender);
    let _ = dawsha_desktop::app::update(&mut app, dawsha_desktop::app::Msg::SetRemoteAccess(true));
    assert!(app.remote_access_enabled);
    assert!(matches!(
        receiver.try_recv(),
        Ok(dawsha_desktop::remote_service::RemoteCommand::Start)
    ));
    let _ = dawsha_desktop::app::update(&mut app, dawsha_desktop::app::Msg::SetRemoteAccess(false));
    assert!(!app.remote_access_enabled);
    assert!(matches!(
        receiver.try_recv(),
        Ok(dawsha_desktop::remote_service::RemoteCommand::Stop)
    ));
}

#[test]
fn window_receives_remote_service_status_updates_on_tick() {
    let mut app = App::new(
        None,
        String::new(),
        dawsha_desktop::settings::Settings::default(),
    );
    let (sender, receiver) = mpsc::channel();
    app.remote_status_receiver = Some(receiver);
    sender
        .send(dawsha_desktop::remote_service::RemoteStatus::Running(
            47_831,
        ))
        .unwrap_or_else(|_| panic!("test window status receiver is available"));
    let _ = dawsha_desktop::app::update(&mut app, dawsha_desktop::app::Msg::Tick);
    assert!(app.remote_access_enabled);
    assert_eq!(
        app.remote_status,
        "Remote server is listening on 127.0.0.1:47831."
    );
}

#[test]
fn settings_permission_changes_reach_the_remote_worker() {
    let mut app = App::new(
        None,
        String::new(),
        dawsha_desktop::settings::Settings::default(),
    );
    let (sender, receiver) = mpsc::channel();
    app.remote_command_sender = Some(sender);
    let _ = dawsha_desktop::app::update(
        &mut app,
        dawsha_desktop::app::Msg::SetRemotePermission(
            dawsha_desktop::remote_service::RemotePermission::Messages,
            true,
        ),
    );
    assert!(app.remote_capabilities.messages);
    assert!(matches!(
        receiver.try_recv(),
        Ok(dawsha_desktop::remote_service::RemoteCommand::SetCapabilities(capabilities))
            if capabilities.messages
    ));
}

#[test]
fn settings_auto_reconnect_toggle_persists_and_reaches_the_worker() {
    let mut app = App::new(
        None,
        String::new(),
        dawsha_desktop::settings::Settings::default(),
    );
    let (sender, receiver) = mpsc::channel();
    app.remote_command_sender = Some(sender);
    let _ = dawsha_desktop::app::update(
        &mut app,
        dawsha_desktop::app::Msg::SetRemoteAutoReconnect(false),
    );
    assert!(!app.settings.remote_auto_reconnect);
    assert_eq!(
        receiver.try_recv().ok(),
        Some(dawsha_desktop::remote_service::RemoteCommand::SetAutoReconnect(false))
    );
}

#[test]
fn turning_remote_access_off_invalidates_in_flight_tunnel_setup() {
    let mut app = App::new(
        None,
        String::new(),
        dawsha_desktop::settings::Settings::default(),
    );
    let generation = std::sync::Arc::new(std::sync::atomic::AtomicU64::new(7));
    app.remote_cancel_generation = Some(generation.clone());
    app.remote_access_enabled = true;
    let (sender, receiver) = mpsc::channel();
    app.remote_command_sender = Some(sender);
    let _ = dawsha_desktop::app::update(&mut app, dawsha_desktop::app::Msg::SetRemoteAccess(false));
    assert_eq!(generation.load(std::sync::atomic::Ordering::Acquire), 8);
    assert_eq!(
        receiver.try_recv().ok(),
        Some(dawsha_desktop::remote_service::RemoteCommand::Stop)
    );
}

#[test]
fn settings_shows_a_pairing_code_returned_by_the_worker() {
    let mut app = App::new(
        None,
        String::new(),
        dawsha_desktop::settings::Settings::default(),
    );
    let (sender, receiver) = mpsc::channel();
    app.remote_status_receiver = Some(receiver);
    sender
        .send(dawsha_desktop::remote_service::RemoteStatus::State {
            pairing: Some(dawsha_remote::PairingCode {
                code: "123456".into(),
                expires_at: 9_999_999_999_999,
            }),
            devices: Vec::new(),
            capabilities: dawsha_remote::Capabilities::default(),
        })
        .unwrap_or_else(|_| panic!("test window status receiver is available"));
    let _ = dawsha_desktop::app::update(&mut app, dawsha_desktop::app::Msg::Tick);
    assert_eq!(
        app.remote_pairing
            .as_ref()
            .map(|pairing| pairing.code.as_str()),
        Some("123456")
    );
}

#[test]
fn settings_shows_the_public_tunnel_address_from_the_worker() {
    let mut app = App::new(
        None,
        String::new(),
        dawsha_desktop::settings::Settings::default(),
    );
    let (sender, receiver) = mpsc::channel();
    app.remote_status_receiver = Some(receiver);
    sender
        .send(dawsha_desktop::remote_service::RemoteStatus::TunnelReady(
            "https://example.trycloudflare.com".into(),
        ))
        .unwrap_or_else(|_| panic!("test window status receiver is available"));
    let _ = dawsha_desktop::app::update(&mut app, dawsha_desktop::app::Msg::Tick);
    assert_eq!(
        app.remote_public_url.as_deref(),
        Some("https://example.trycloudflare.com")
    );
}

#[test]
fn reconnecting_worker_status_keeps_remote_access_enabled_and_hides_the_old_link() {
    let mut app = App::new(
        None,
        String::new(),
        dawsha_desktop::settings::Settings::default(),
    );
    app.remote_public_url = Some("https://old.trycloudflare.com".into());
    app.remote_pairing = Some(dawsha_remote::PairingCode {
        code: "123456".into(),
        expires_at: 9_999_999_999_999,
    });
    let (sender, receiver) = mpsc::channel();
    app.remote_status_receiver = Some(receiver);
    sender
        .send(dawsha_desktop::remote_service::RemoteStatus::Reconnecting {
            attempt: 2,
            delay: Duration::from_secs(5),
        })
        .unwrap_or_else(|_| panic!("test window status receiver is available"));
    let _ = dawsha_desktop::app::update(&mut app, dawsha_desktop::app::Msg::Tick);
    assert!(app.remote_access_enabled);
    assert!(app.remote_public_url.is_none());
    assert!(app.remote_pairing.is_none());
}

#[test]
fn settings_requires_confirmation_before_removing_a_paired_device() {
    let mut app = App::new(
        None,
        String::new(),
        dawsha_desktop::settings::Settings::default(),
    );
    app.remote_devices.push(dawsha_remote::Device {
        id: "device-1".into(),
        name: "My phone".into(),
        paired_at: 100,
        last_seen_at: 200,
    });
    let (sender, receiver) = mpsc::channel();
    app.remote_command_sender = Some(sender);
    let _ = dawsha_desktop::app::update(
        &mut app,
        dawsha_desktop::app::Msg::AskRemoveRemoteDevice("device-1".into()),
    );
    assert_eq!(
        app.remote_remove_device
            .as_ref()
            .map(|device| device.name.as_str()),
        Some("My phone")
    );
    assert!(receiver.try_recv().is_err());
    let _ = dawsha_desktop::app::update(
        &mut app,
        dawsha_desktop::app::Msg::ConfirmRemoveRemoteDevice,
    );
    assert!(app.remote_remove_device.is_none());
    assert_eq!(
        receiver.try_recv().ok(),
        Some(dawsha_desktop::remote_service::RemoteCommand::RemoveDevice(
            "device-1".into()
        ))
    );
}

#[test]
fn window_correlates_a_remote_start_with_its_supervisor_snapshot() {
    let mut app = App::new(
        None,
        String::new(),
        dawsha_desktop::settings::Settings::default(),
    );
    let (reply, receiver) = mpsc::channel();
    app.remote_pending_starts.push(PendingStart {
        kind: Kind::Codex,
        folder: "C:\\Work\\Dawsha".into(),
        reply,
        deadline: std::time::Instant::now() + Duration::from_secs(5),
    });
    remote::session_started(&mut app, SessionId(42), Kind::Codex, "C:\\Work\\Dawsha");
    assert_eq!(
        receiver.recv().ok(),
        Some(Ok(RemoteReply::Json(
            serde_json::json!({"id":"s-000000000000002a"})
        )))
    );
    assert!(app.remote_pending_starts.is_empty());
}

#[test]
fn expired_remote_start_is_removed_before_a_late_snapshot() {
    let mut app = App::new(
        None,
        String::new(),
        dawsha_desktop::settings::Settings::default(),
    );
    let (reply, receiver) = mpsc::channel();
    app.remote_pending_starts.push(PendingStart {
        kind: Kind::Codex,
        folder: "C:\\Work\\Dawsha".into(),
        reply,
        deadline: std::time::Instant::now() - Duration::from_millis(1),
    });
    remote::session_started(&mut app, SessionId(43), Kind::Codex, "C:\\Work\\Dawsha");
    assert_eq!(receiver.try_recv(), Err(mpsc::TryRecvError::Disconnected));
    assert!(app.remote_pending_starts.is_empty());
}

#[test]
fn remote_start_rejects_projects_outside_saved_settings() {
    let mut app = App::new(
        None,
        String::new(),
        dawsha_desktop::settings::Settings::default(),
    );
    allow_phones(&app);
    let request = serde_json::json!({"projectId":"project-0","agent":"codex","cols":80,"rows":24});
    let (bridge, receiver) = RemoteBridge::new();
    let worker =
        std::thread::spawn(move || bridge.request(RemoteRequest::StartSession { request }));
    let envelope = receiver
        .recv()
        .unwrap_or_else(|_| panic!("window receives start request"));
    remote::answer(&mut app, envelope);
    assert_eq!(
        worker.join().ok(),
        Some(Err(
            "That project is not configured for remote sessions.".into()
        ))
    );
}

#[test]
fn remote_session_listing_keeps_saved_project_ids_and_names() {
    let mut app = App::new(
        None,
        String::new(),
        dawsha_desktop::settings::Settings::default(),
    );
    app.settings.folder = Some("C:\\Work\\Dawsha".into());
    let (bridge, receiver) = RemoteBridge::new();
    let worker = std::thread::spawn(move || bridge.request(RemoteRequest::ListSessions));
    let envelope = receiver
        .recv()
        .unwrap_or_else(|_| panic!("window receives session list request"));
    remote::answer(&mut app, envelope);
    let result = worker
        .join()
        .ok()
        .and_then(Result::ok)
        .and_then(|reply| match reply {
            RemoteReply::Json(value) => Some(value),
            _ => None,
        });
    assert_eq!(
        result.and_then(|value| value.pointer("/projects/0/id").cloned()),
        Some(serde_json::json!(remote::project_id("C:\\Work\\Dawsha")))
    );
}

#[test]
fn remote_resume_requires_a_cached_session_for_the_same_agent() {
    let mut app = App::new(
        None,
        String::new(),
        dawsha_desktop::settings::Settings::default(),
    );
    allow_phones(&app);
    app.settings.folder = Some("C:\\Work\\Dawsha".into());
    let allowed = serde_json::json!({
        "projectId":remote::project_id("C:\\Work\\Dawsha"), "agent":"claude", "sessionId":"session_123", "cols":80, "rows":24
    });
    let (bridge, receiver) = RemoteBridge::new();
    let worker = std::thread::spawn(move || {
        bridge.request(RemoteRequest::StartSessionVerified {
            request: allowed,
            folder: "C:\\Work\\Dawsha".into(),
            available: true,
            deadline: std::time::Instant::now() + Duration::from_secs(5),
        })
    });
    let envelope = receiver
        .recv()
        .unwrap_or_else(|_| panic!("window receives session start request"));
    remote::answer(&mut app, envelope);
    assert_eq!(
        worker.join().ok(),
        Some(Err("The session supervisor is unavailable.".into()))
    );
    let wrong_agent = serde_json::json!({
        "projectId":remote::project_id("C:\\Work\\Dawsha"), "agent":"codex", "sessionId":"session_123", "cols":80, "rows":24
    });
    let (bridge, receiver) = RemoteBridge::new();
    let worker = std::thread::spawn(move || {
        bridge.request(RemoteRequest::StartSessionVerified {
            request: wrong_agent,
            folder: "C:\\Work\\Dawsha".into(),
            available: false,
            deadline: std::time::Instant::now() + Duration::from_secs(5),
        })
    });
    let envelope = receiver
        .recv()
        .unwrap_or_else(|_| panic!("window receives invalid resume request"));
    remote::answer(&mut app, envelope);
    assert_eq!(
        worker.join().ok(),
        Some(Err(
            "That session is not available for this project and agent.".into()
        ))
    );
}

#[test]
fn late_resume_scan_cannot_replace_sessions_for_a_new_folder() {
    let mut app = App::new(
        None,
        String::new(),
        dawsha_desktop::settings::Settings::default(),
    );
    app.resume_request = 2;
    let stale = dawsha_desktop::app::ResumeEntry {
        folder: "C:\\Work\\Old".into(),
        session: dawsha_agents::scan::Resumable {
            agent: dawsha_agents::scan::Agent::Claude,
            id: "old_session".into(),
            title: "Old folder session".into(),
            modified: std::time::SystemTime::UNIX_EPOCH,
        },
    };
    let _ = dawsha_desktop::app::update(
        &mut app,
        dawsha_desktop::app::Msg::ResumeList {
            request: 1,
            entries: vec![stale],
            stamps: Default::default(),
            missing: Vec::new(),
        },
    );
    assert!(app.resumable.is_none());
}
