//! Completed shell commands and their long-running background notifications.

use super::{App, Msg};
use crate::notify::append_history;
use crate::notify_toast;
use crate::pane::Kind;
use dawsha_core::ids::SessionId;
use dawsha_system::NotificationText;
use iced::Task;

/// Whether Dawsha 1's duration, focused-terminal and notification settings allow a shell notice.
pub fn should_notify_terminal_command(app: &App, session: SessionId, duration_ms: u64) -> bool {
    if duration_ms < 30_000 || !app.settings.notify_long_commands || !app.settings.notify_needs {
        return false;
    }
    app.panes.iter().enumerate().any(|(index, pane)| {
        pane.snapshot.session == session
            && pane.kind == Kind::Shell
            && !(app.window_focused
                && app.window_visible
                && app.focused == index
                && matches!(
                    app.layout,
                    super::Layout::Grid | super::Layout::Focus | super::Layout::Chat
                ))
    })
}

/// Delivers one finished-command notice off the window thread when the pane is not visible.
pub(super) fn completed(
    app: &App,
    session: SessionId,
    exit_code: i32,
    duration_ms: u64,
    command: String,
    folder: String,
) -> Task<Msg> {
    if !should_notify_terminal_command(app, session, duration_ms) {
        return Task::none();
    }
    let marker = if exit_code == 0 { "✓" } else { "✗" };
    let short_command = command.chars().take(156).collect::<String>();
    let title = format!("{marker} {short_command}");
    let project = folder_name(&folder).unwrap_or_else(|| "Shell".into());
    let text = NotificationText {
        title: title.clone(),
        body: format!("{} · {project}", command_duration(duration_ms)),
        attribution: project.clone(),
    };
    let sound = app.settings.notification_sound;
    let notification_folder = app.notification_folder.clone();
    crate::work::perform(
        async move {
            let mut failures = Vec::new();
            if let Err(error) = notify_toast::show(&text, !sound, session.0, None) {
                failures.push(error);
            }
            if let Some(folder) = notification_folder {
                if let Err(error) = append_history(&folder, |id| {
                    serde_json::json!({
                        "id": id,
                        "message": format!("{title} · {}", command_duration(duration_ms)),
                        "kind": "done",
                        "source": "terminal",
                        "at": crate::services::now_millis(),
                        "read": false,
                        "target": { "type": "pane", "paneId": session.0.to_string() },
                        "group": project
                    })
                }) {
                    failures.push(error);
                }
            }
            if failures.is_empty() {
                Ok(())
            } else {
                Err(failures.join(" "))
            }
        },
        Msg::Notified,
    )
}

fn command_duration(milliseconds: u64) -> String {
    if milliseconds < 1000 {
        format!("{}.{:01}s", milliseconds / 100, (milliseconds % 100) / 10)
    } else {
        let seconds = milliseconds / 1000;
        if seconds < 60 {
            format!("{seconds}s")
        } else {
            format!("{}m {}s", seconds / 60, seconds % 60)
        }
    }
}

fn folder_name(folder: &str) -> Option<String> {
    folder
        .trim_end_matches(['\\', '/'])
        .rsplit(['\\', '/'])
        .next()
        .filter(|name| !name.is_empty())
        .map(str::to_owned)
}
