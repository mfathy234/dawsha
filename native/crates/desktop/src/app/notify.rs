//! Notifications for sessions that need the user: the scan that decides what to record and show, the delivery
//! off the window's thread, and the window's response to a clicked toast.

use super::{App, Msg};
use crate::notify::{append_history, needs_entry, needs_text, NeedsEvents};
use crate::notify_toast;
use crate::pane::{status_tail, Pane};
use dawsha_core::ids::SessionId;
use dawsha_core::message::Message;
use dawsha_status::rules::detect_permission_prompt;
use dawsha_status::rules::RuleState;
use dawsha_system::NotificationText;
use iced::Task;

/// One pane's notification for this scan: what to record, and what to show.
pub struct NeedsAlert {
    session: SessionId,
    title: String,
    project: Option<String>,
    events: NeedsEvents,
    text: NotificationText,
    prompt: Option<String>,
}

struct DoneAlert {
    session: SessionId,
    title: String,
    project: Option<String>,
}

/// Decides, for each pane, whether it started waiting or should be announced, and delivers those notices off the
/// window's thread. Nothing is shown while the window is focused on the pane that is waiting.
pub(super) fn needs_scan(app: &mut App) -> Task<Msg> {
    let open: Vec<SessionId> = app.panes.iter().map(|p| p.snapshot.session).collect();
    app.needs.retain(&open);
    let mut completed = done_notices(app);
    if super::news::settling(app) {
        completed.clear();
    }
    super::news::finished(app, &completed);
    let mut alerts = Vec::new();
    let mut done = Vec::new();
    // A snoozed session is quiet until it wakes; one that needs the owner wakes first.
    let watched = app.watched();
    let awake = app.panes.iter().enumerate();
    for (index, pane) in awake.filter(|(_, pane)| pane.mine.snooze.is_none()) {
        let waiting = pane.activity == Some(RuleState::Blocked);
        if completed.contains(&pane.snapshot.session) {
            done.push(DoneAlert {
                session: pane.snapshot.session,
                title: pane.name.clone(),
                project: pane
                    .launch
                    .as_ref()
                    .and_then(|launch| folder_name(&launch.cwd)),
            });
        }
        let events = app.needs.observe(
            pane.snapshot.session,
            waiting,
            app.window_focused,
            watched == Some(index),
        );
        if events.record || events.toast {
            alerts.push(alert(pane, events));
        }
    }
    if alerts.is_empty() && done.is_empty() {
        return Task::none();
    }
    // The preview keeps its own history: Dawsha 1 may be running and writing its file.
    let Some(folder) = app.notification_folder.clone() else {
        return Task::none();
    };
    let now = crate::services::now_millis();
    let show_toasts = app.settings.notify_needs;
    let sound = app.settings.notification_sound;
    crate::work::perform(
        async move { deliver(&folder, alerts, done, show_toasts, sound, now) },
        Msg::Notified,
    )
}

/// Applies the settled-turn watch to the current window state and returns unseen sessions that just finished.
pub fn done_notices(app: &mut App) -> Vec<SessionId> {
    let open: Vec<SessionId> = app.panes.iter().map(|pane| pane.snapshot.session).collect();
    app.done.retain(&open);
    let watched = app.watched();
    app.panes
        .iter()
        .enumerate()
        .filter_map(|(index, pane)| {
            let completed = app.done.observe(
                pane.snapshot.session,
                pane.activity == Some(RuleState::Working),
                pane.activity == Some(RuleState::Blocked),
            );
            let seen = watched == Some(index);
            (completed && !seen && pane.mine.snooze.is_none()).then_some(pane.snapshot.session)
        })
        .collect()
}

fn alert(pane: &Pane, events: NeedsEvents) -> NeedsAlert {
    let project = pane
        .launch
        .as_ref()
        .and_then(|launch| folder_name(&launch.cwd));
    let lines = pane.live_lines();
    let tail = status_tail(lines);
    let agent = pane.kind.agent().unwrap_or("shell");
    // Without the prompt the notice has no Allow, and a click opens the session. A toast holds less than a card, so
    // its own words must also carry the whole command.
    let said = dawsha_status::prompt::whole_command(&tail)
        .is_some_and(|command| dawsha_system::toast_shows_whole(&command));
    let answerable =
        said && detect_permission_prompt(&tail, agent) && crate::home_needs::shows_all(&tail);
    let prompt = answerable.then(|| tail.clone());
    NeedsAlert {
        session: pane.snapshot.session,
        title: pane.name.clone(),
        project: project.clone(),
        events,
        text: needs_text(&pane.name, project.as_deref(), agent, &tail),
        prompt,
    }
}

/// The last folder of a launch folder, for the project name in notices.
fn folder_name(cwd: &str) -> Option<String> {
    cwd.trim_end_matches(['\\', '/'])
        .rsplit(['\\', '/'])
        .next()
        .filter(|name| !name.is_empty())
        .map(str::to_owned)
}

/// Writes the history lines and shows the toasts, one after the other. Every failure is reported, not just the first.
fn deliver(
    folder: &std::path::Path,
    alerts: Vec<NeedsAlert>,
    done: Vec<DoneAlert>,
    show_toasts: bool,
    sound: bool,
    now: i64,
) -> Result<(), String> {
    let mut failures = Vec::new();
    for alert in &alerts {
        if alert.events.record {
            let entry = |id| {
                needs_entry(
                    id,
                    &alert.title,
                    alert.project.as_deref(),
                    alert.session,
                    now,
                )
            };
            if let Err(e) = append_history(folder, entry) {
                failures.push(e);
            }
        }
        if alert.events.toast && show_toasts {
            if let Err(e) =
                notify_toast::show(&alert.text, !sound, alert.session.0, alert.prompt.clone())
            {
                failures.push(e);
            }
        }
    }
    for alert in done {
        let text = NotificationText {
            title: format!("{} is done", alert.title),
            body: "Finished and waiting for you.".into(),
            attribution: alert.project.clone().unwrap_or_default(),
        };
        if let Err(error) = append_history(folder, |id| {
            let mut entry = serde_json::json!({
                "id": id,
                "message": text.title,
                "kind": "done",
                "source": "done",
                "at": now,
                "read": false,
                "target": {"type": "pane", "paneId": alert.session.0.to_string()}
            });
            if let Some(project) = alert.project.as_deref() {
                entry["group"] = serde_json::json!(project);
            }
            entry
        }) {
            failures.push(error);
        }
        if show_toasts {
            if let Err(error) = notify_toast::show(&text, !sound, alert.session.0, None) {
                failures.push(error);
            }
        }
    }
    if failures.is_empty() {
        Ok(())
    } else {
        Err(failures.join(" "))
    }
}

/// Focuses the pane of each toast the user clicked, and brings the window to the front.
pub(super) fn notify_clicks() -> Task<Msg> {
    let activations = notify_toast::take_activations();
    if activations.is_empty() {
        return Task::none();
    }
    Task::batch(
        activations
            .into_iter()
            .map(Msg::NotifyActivated)
            .map(Task::done),
    )
}

/// Applies a toast activation only while its original approval prompt is still on screen.
pub(super) fn activated(app: &mut App, activation: notify_toast::Activation) -> Task<Msg> {
    let Some(index) = app
        .panes
        .iter()
        .position(|p| p.snapshot.session == SessionId(activation.session))
    else {
        return Task::none();
    };
    if let (Some(answer), Some(prompt)) = (activation.answer, activation.prompt) {
        let pane = &app.panes[index];
        let agent = pane.kind.agent().unwrap_or("shell");
        let tail = status_tail(pane.live_lines());
        let valid = tail == prompt
            && detect_permission_prompt(&tail, agent)
            && !pane.ended()
            && (!answer || crate::home_needs::shows_all(&tail));
        if valid {
            app.send(Message::Input {
                session: SessionId(activation.session),
                bytes: if answer {
                    b"\r".to_vec()
                } else {
                    b"\x1b".to_vec()
                },
            });
            return Task::none();
        }
    }
    Task::batch([show_window(), Task::done(Msg::Focus(index))])
}

fn show_window() -> Task<Msg> {
    iced::window::latest().then(|id| match id {
        Some(id) => Task::batch([
            iced::window::set_mode(id, iced::window::Mode::Windowed),
            iced::window::minimize(id, false),
            iced::window::gain_focus(id),
        ]),
        None => Task::none(),
    })
}

/// Records one line in the notification history and shows it as a toast, off the window's thread.
pub(super) fn say(app: &mut App, line: String, session: Option<u64>) -> Task<Msg> {
    let Some(folder) = app.notification_folder.clone() else {
        return Task::none();
    };
    let show_toasts = app.settings.notify_needs && !app.window_focused;
    let sound = app.settings.notification_sound;
    let now = crate::services::now_millis();
    crate::work::perform(
        async move {
            append_history(&folder, |id| {
                let mut entry = serde_json::json!({
                    "id": id, "message": line, "kind": "needs", "source": "needs",
                    "at": now, "read": false
                });
                if let Some(session) = session {
                    entry["target"] =
                        serde_json::json!({"type": "pane", "paneId": session.to_string()});
                }
                entry
            })?;
            if show_toasts {
                let text = NotificationText {
                    title: "Orchestrator".into(),
                    body: line.clone(),
                    attribution: String::new(),
                };
                notify_toast::show(&text, !sound, session.unwrap_or_default(), None)?;
            }
            Ok::<(), String>(())
        },
        Msg::Notified,
    )
}
