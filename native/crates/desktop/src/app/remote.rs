//! Remote access on the window thread: the requests and service updates read on each tick, the
//! Settings actions, and sessions a phone starts.

use super::prefs::change_settings;
use super::{App, Msg, LAUNCHERS};
use crate::pane::Kind;
use crate::remote_service::{RemoteCommand, RemotePermission, RemoteStatus};
use dawsha_remote::Capabilities;
use iced::Task;
use std::time::Instant;

const UNAVAILABLE: &str = "The remote access service is unavailable.";

/// Where remote access stands, for the status line.
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq)]
pub enum RemotePhase {
    /// Turned off.
    #[default]
    Off,
    /// The tunnel is opening.
    Connecting,
    /// Phones can reach this computer.
    Reachable,
    /// The tunnel is being opened again.
    Reconnecting,
    /// The tunnel stopped and is not being opened again.
    Dropped,
    /// It could not start.
    Failed,
}

/// The other actions of the Remote access page.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum RemoteUiMsg {
    /// Ask before letting phones do something that changes this computer.
    Ask(RemotePermission),
    /// Do not turn it on.
    CancelAsk,
    /// Say so on this computer when the address changes.
    NotifyLink(bool),
    /// Let the phone raise notifications.
    Alerts(bool),
    /// Only while this computer is idle.
    OnlyAway(bool),
    /// How many idle minutes count as away.
    AwayMinutes(u8),
    /// Let phones allow edits to CI and config files.
    ConfigEdits(bool),
    /// Ask before phones may allow edits to CI and config files.
    AskConfigEdits,
    /// Ask before installing the tunnel program.
    AskInstall,
    /// Install it.
    Install,
    /// Copy the public address.
    CopyLink,
    /// Check that the address answers.
    Test,
    /// Open a new tunnel.
    Reconnect,
    /// Type a new PIN email in place of the saved one.
    ChangeEmail,
    /// What is typed in the PIN email box.
    EmailDraft(String),
    /// Keep the typed address.
    SaveEmail,
    /// Leave the saved address as it was.
    CancelEmail,
    /// Ask before removing the PIN email.
    AskRemoveEmail,
    /// Remove it.
    RemoveEmail,
}

/// Everything remote access does on one tick.
pub(super) fn tick(app: &mut App) {
    let requests = app
        .remote_receiver
        .as_ref()
        .map(|receiver| receiver.try_iter().collect::<Vec<_>>())
        .unwrap_or_default();
    for request in requests {
        crate::remote::answer(app, request);
    }
    let now = Instant::now();
    crate::remote::expire_starts(app, now);
    crate::remote::advance_approval_answers(app, now);
    crate::remote::advance_chat_sends(app, now);
    let statuses = app
        .remote_status_receiver
        .as_ref()
        .map(|receiver| receiver.try_iter().collect::<Vec<_>>())
        .unwrap_or_default();
    for status in statuses {
        apply(app, status);
    }
    app.remote_install.drain();
    renew_code(app);
}

/// Runs the install the person just agreed to; a second yes while it runs does nothing.
fn install(app: &mut App) {
    if !std::mem::take(&mut app.remote_install.asking) || app.remote_install.running.is_some() {
        return;
    }
    app.remote_install = crate::remote_install::InstallState {
        running: Some(crate::remote_install::start()),
        ..Default::default()
    };
}

fn apply(app: &mut App, status: RemoteStatus) {
    match status {
        RemoteStatus::Off => {
            app.remote_phase = RemotePhase::Off;
            app.remote_access_enabled = false;
            app.remote_status = "Remote access is off.".to_owned();
            app.remote_pairing = None;
            app.remote_public_url = None;
        }
        RemoteStatus::Running(port) => {
            app.remote_phase = RemotePhase::Connecting;
            app.remote_access_enabled = true;
            app.remote_status = format!("Remote server is listening on 127.0.0.1:{port}.");
        }
        RemoteStatus::TunnelReady(url) => {
            app.remote_phase = RemotePhase::Reachable;
            link_changed(app, &url);
            app.remote_status = format!("Remote access is ready at {url}.");
            app.remote_public_url = Some(url);
        }
        RemoteStatus::Reconnecting { attempt, delay } => {
            app.remote_phase = RemotePhase::Reconnecting;
            app.remote_access_enabled = true;
            app.remote_pairing = None;
            app.remote_public_url = None;
            app.remote_status = format!(
                "Remote tunnel reconnecting (attempt {attempt}) in {} seconds.",
                delay.as_secs()
            );
        }
        RemoteStatus::TunnelDropped(message) => {
            app.remote_phase = RemotePhase::Dropped;
            app.remote_access_enabled = true;
            app.remote_pairing = None;
            app.remote_public_url = None;
            app.remote_status = message;
        }
        RemoteStatus::Error(message) => {
            app.remote_phase = RemotePhase::Failed;
            app.remote_access_enabled = false;
            app.remote_public_url = None;
            app.remote_status = message;
        }
        RemoteStatus::Notice(message) => app.remote_status = message,
        RemoteStatus::State {
            pairing, devices, ..
        } => {
            if pairing.is_some() {
                app.remote_pairing = pairing;
                app.remote_code_asked = false;
            }
            app.remote_devices = devices;
        }
    }
}

/// Tells the person that phones holding the old address cannot use it any more.
fn link_changed(app: &mut App, url: &str) {
    let changed = app
        .remote_last_url
        .as_ref()
        .is_some_and(|(last, _)| last != url);
    if changed {
        app.remote_link_changed = Some(crate::services::now_millis());
    }
    app.remote_last_url = Some((url.to_owned(), crate::services::now_millis()));
    if !changed || !app.settings.remote.notify_link_change {
        return;
    }
    app.status = "The address changed. Scan the new code on your phone.".to_owned();
    let text = dawsha_system::NotificationText {
        title: "Remote Access has a new link".to_owned(),
        body: "Your phone cannot use the old link. Open Remote Access and scan the new code."
            .to_owned(),
        attribution: String::new(),
    };
    if app.notification_folder.is_none() {
        return;
    }
    if let Err(error) = crate::notify_toast::show(&text, false, 0, None) {
        app.status = error;
    }
}

/// Replaces an expired pairing code while the page showing it is open.
fn renew_code(app: &mut App) {
    let shown = app.show_settings
        && app.settings_section == super::SettingsSection::RemoteAccess
        && app.remote_public_url.is_some();
    if !shown || app.remote_code_asked {
        return;
    }
    let expired = app.remote_pairing.as_ref().is_some_and(|code| {
        u64::try_from(crate::services::now_millis()).is_ok_and(|now| code.expires_at <= now)
    });
    if expired {
        app.remote_code_asked = true;
        command(app, RemoteCommand::CreatePairingCode);
    }
}

fn command(app: &mut App, command: RemoteCommand) -> bool {
    let sent = app
        .remote_command_sender
        .as_ref()
        .is_some_and(|sender| sender.send(command).is_ok());
    if !sent {
        app.remote_status = UNAVAILABLE.to_owned();
    }
    sent
}

fn cancel_setup(app: &App) {
    if let Some(generation) = &app.remote_cancel_generation {
        generation.fetch_add(1, std::sync::atomic::Ordering::AcqRel);
    }
}

pub(super) fn set_access(app: &mut App, enabled: bool) {
    if app.remote_access_enabled != enabled {
        cancel_setup(app);
    }
    app.remote_access_enabled = enabled;
    app.remote_phase = if enabled {
        RemotePhase::Connecting
    } else {
        RemotePhase::Off
    };
    app.remote_status = if enabled {
        "Starting the remote server…".to_owned()
    } else {
        "Stopping remote access…".to_owned()
    };
    let next = if enabled {
        RemoteCommand::Start
    } else {
        RemoteCommand::Stop
    };
    if !command(app, next) {
        app.remote_phase = RemotePhase::Failed;
        app.remote_access_enabled = false;
    }
}

pub(super) fn set_auto_reconnect(app: &mut App, enabled: bool) {
    change_settings(app, |settings| settings.remote_auto_reconnect = enabled);
    if app.remote_command_sender.is_some() {
        command(app, RemoteCommand::SetAutoReconnect(enabled));
    }
}

/// The PIN email row while it is being changed.
#[derive(Debug, Default)]
pub struct PinEmail {
    pub draft: Option<String>,
    pub error: bool,
    /// The question before the address is removed is open.
    pub removing: bool,
}

fn set_pin_email(app: &mut App, email: String) {
    app.remote_email = PinEmail::default();
    // A tunnel that is open keeps the gate it was opened with.
    if app.remote_access_enabled {
        return;
    }
    change_settings(app, |settings| settings.remote_pin_email = email.clone());
    if app.remote_command_sender.is_some() {
        command(app, RemoteCommand::SetPinEmail(email));
    }
}

pub(super) fn create_code(app: &mut App) {
    if app.remote_command_sender.is_some() {
        command(app, RemoteCommand::CreatePairingCode);
    } else {
        app.remote_status = "Turn on Remote access before creating a pairing code.".into();
    }
}

fn with_permission(
    mut capabilities: Capabilities,
    permission: RemotePermission,
    enabled: bool,
) -> Capabilities {
    let slot = match permission {
        RemotePermission::Commands => &mut capabilities.commands,
        RemotePermission::Answers => &mut capabilities.answers,
        RemotePermission::Messages => &mut capabilities.messages,
        RemotePermission::Sessions => &mut capabilities.sessions,
        RemotePermission::FullOutput => &mut capabilities.full_output,
    };
    *slot = enabled;
    capabilities
}

/// Turns one permission on or off: at once for the server, and saved for next time.
pub(super) fn set_permission(app: &mut App, permission: RemotePermission, enabled: bool) {
    app.remote_confirm_permission = None;
    let capabilities = with_permission(app.remote_capabilities, permission, enabled);
    app.remote_capabilities = capabilities;
    app.remote_permissions.set(capabilities);
    change_settings(app, |settings| settings.remote.capabilities = capabilities);
    if app.remote_command_sender.is_some() {
        command(app, RemoteCommand::SetCapabilities(capabilities));
    }
}

pub(super) fn ask_remove(app: &mut App, id: &str) {
    app.remote_remove_device = app
        .remote_devices
        .iter()
        .find(|device| device.id == id)
        .cloned();
}

pub(super) fn confirm_remove(app: &mut App) {
    if let Some(device) = app.remote_remove_device.take() {
        command(app, RemoteCommand::RemoveDevice(device.id));
    }
}

pub(super) fn update(app: &mut App, message: RemoteUiMsg) -> Task<Msg> {
    match message {
        RemoteUiMsg::Ask(permission) => app.remote_confirm_permission = Some(permission),
        RemoteUiMsg::CancelAsk => {
            app.remote_email.removing = false;
            app.remote_confirm_permission = None;
            app.remote_confirm_config = false;
            app.remote_install.asking = false;
        }
        RemoteUiMsg::AskConfigEdits => app.remote_confirm_config = true,
        RemoteUiMsg::AskInstall => app.remote_install.asking = true,
        RemoteUiMsg::Install => install(app),
        RemoteUiMsg::NotifyLink(on) => {
            change_settings(app, |s| s.remote.notify_link_change = on);
        }
        RemoteUiMsg::Alerts(on) => change_settings(app, |s| s.remote.approvals_notify = on),
        RemoteUiMsg::OnlyAway(on) => {
            change_settings(app, |s| s.remote.approvals_only_when_away = on);
        }
        RemoteUiMsg::AwayMinutes(minutes) => change_settings(app, |s| {
            s.remote.approvals_away_minutes = minutes.clamp(1, 60);
        }),
        RemoteUiMsg::ConfigEdits(on) => {
            app.remote_confirm_config = false;
            change_settings(app, |s| s.remote.approvals_allow_config_edits = on);
        }
        RemoteUiMsg::CopyLink => {
            if let Some(url) = app.remote_public_url.clone() {
                app.status = "Copied".to_owned();
                return iced::clipboard::write(format!("{url}/dawsha/"));
            }
        }
        RemoteUiMsg::Test => {
            command(app, RemoteCommand::CheckHealth);
        }
        RemoteUiMsg::ChangeEmail => {
            app.remote_email.draft = Some(app.settings.remote_pin_email.clone());
        }
        RemoteUiMsg::EmailDraft(text) => app.remote_email.draft = Some(text),
        RemoteUiMsg::SaveEmail => {
            let email = app
                .remote_email
                .draft
                .as_deref()
                .unwrap_or_default()
                .trim()
                .to_string();
            if crate::tunnel::valid_email(&email) {
                set_pin_email(app, email);
            } else {
                app.remote_email.error = true;
            }
        }
        RemoteUiMsg::CancelEmail => app.remote_email = PinEmail::default(),
        RemoteUiMsg::AskRemoveEmail => app.remote_email.removing = true,
        RemoteUiMsg::RemoveEmail => set_pin_email(app, String::new()),
        RemoteUiMsg::Reconnect => {
            cancel_setup(app);
            if command(app, RemoteCommand::Stop) {
                app.remote_access_enabled = false;
                set_access(app, true);
            }
        }
    }
    Task::none()
}

/// Starts one remote session in a project already configured in this window.
pub(crate) fn remote_start(
    app: &mut App,
    request: &serde_json::Value,
) -> Result<(Kind, String), String> {
    remote_start_checked(app, request, None)
}

/// Starts a saved session after its transcript was rechecked off the window thread.
pub(crate) fn remote_start_verified(
    app: &mut App,
    request: &serde_json::Value,
    checked_folder: &str,
    available: bool,
) -> Result<(Kind, String), String> {
    remote_start_checked(app, request, Some((checked_folder, available)))
}

fn remote_start_checked(
    app: &mut App,
    request: &serde_json::Value,
    verified_session: Option<(&str, bool)>,
) -> Result<(Kind, String), String> {
    const UNSUPPORTED: &str = "That agent is not supported for remote sessions.";
    let invalid = || "Invalid session request.".to_owned();
    let object = request.as_object().ok_or_else(invalid)?;
    if object
        .keys()
        .any(|key| !["projectId", "agent", "sessionId", "cols", "rows"].contains(&key.as_str()))
    {
        return Err(
            "Remote session requests can only choose a configured project, agent, and session."
                .to_owned(),
        );
    }
    let text = |name: &str| request.get(name).and_then(serde_json::Value::as_str);
    let project_id = text("projectId").ok_or_else(invalid)?;
    let agent = text("agent").unwrap_or("claude");
    let size = |name: &str, low: u64, high: u64| {
        request
            .get(name)
            .and_then(serde_json::Value::as_u64)
            .filter(|value| (low..=high).contains(value))
            .and_then(|value| u16::try_from(value).ok())
            .ok_or_else(|| "Invalid session size.".to_owned())
    };
    let cols = size("cols", 2, 400)?;
    let rows = size("rows", 1, 200)?;
    let (launcher, session_agent) = match agent {
        "claude" => (1, dawsha_agents::scan::Agent::Claude),
        "codex" => (2, dawsha_agents::scan::Agent::Codex),
        _ => return Err(UNSUPPORTED.to_owned()),
    };
    let kind = LAUNCHERS
        .get(launcher)
        .map(|item| item.0)
        .ok_or_else(|| UNSUPPORTED.to_owned())?;
    let folder = crate::remote::configured_folder(app, project_id)
        .ok_or_else(|| "That project is not configured for remote sessions.".to_owned())?;
    let resume = match request.get("sessionId") {
        None => Vec::new(),
        Some(value) => {
            let id = value
                .as_str()
                .filter(|id| {
                    !id.is_empty()
                        && id.len() <= 128
                        && id
                            .chars()
                            .all(|c| c.is_ascii_alphanumeric() || matches!(c, '_' | '-'))
                })
                .ok_or_else(|| "Invalid session ID.".to_owned())?;
            if verified_session != Some((folder.as_str(), true)) {
                return Err("That session is not available for this project and agent.".to_owned());
            }
            dawsha_agents::scan::resume_args(session_agent, id)
        }
    };
    if app.link.is_none() {
        return Err("The session supervisor is unavailable.".to_owned());
    }
    super::launch::spawn_launcher_sized(app, launcher, resume, folder.clone(), Some((cols, rows)));
    Ok((kind, folder))
}

/// Resolves a live desktop session to its saved transcript request without touching disk.
pub(crate) fn remote_chat_request(
    app: &App,
    id: &str,
    version: Option<String>,
) -> Result<dawsha_timeline::log_tail::LogRequest, String> {
    let session = id
        .parse::<dawsha_core::ids::SessionId>()
        .map_err(|_| "Invalid session.".to_owned())?;
    let pane = app
        .panes
        .iter()
        .find(|pane| pane.snapshot.session == session && !pane.ended())
        .ok_or_else(|| "That session is no longer running.".to_owned())?;
    if !matches!(pane.kind, Kind::Claude | Kind::Codex) {
        return Err("Chat is available for Claude and Codex sessions.".to_owned());
    }
    let mut request = super::session::request_for(pane)
        .ok_or_else(|| "The agent session is not ready for chat.".to_owned())?;
    request.version = version;
    Ok(request)
}
