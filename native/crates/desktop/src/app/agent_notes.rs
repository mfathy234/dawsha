//! What agent control leaves in the notification history, and the toast for a question while the window is away.

use super::{App, Msg};
use crate::notify::append_history;
use dawsha_system::NotificationText;
use iced::Task;

fn record(
    app: &App,
    message: String,
    kind: &'static str,
    toast: bool,
    pane: Option<String>,
) -> Task<Msg> {
    let folder = app.notification_folder.clone();
    let toast = toast && !app.window_focused && app.settings.notify_needs;
    let sound = app.settings.notification_sound;
    if folder.is_none() && !toast {
        return Task::none();
    }
    crate::work::perform(
        async move {
            let mut failures = Vec::new();
            if toast {
                let text = NotificationText {
                    title: message.clone(),
                    body: "An agent is waiting for your answer.".into(),
                    attribution: "Dawsha".into(),
                };
                if let Err(error) = crate::notify_toast::show(&text, !sound, 0, None) {
                    failures.push(error);
                }
            }
            if let Some(folder) = folder {
                if let Err(error) = append_history(&folder, |id| {
                    let mut entry = serde_json::json!({
                        "id": id,
                        "message": message,
                        "kind": kind,
                        "source": "app",
                        "at": crate::services::now_millis(),
                        "read": false,
                    });
                    if let Some(pane) = pane {
                        entry["target"] = serde_json::json!({"type": "pane", "paneId": pane});
                    }
                    entry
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

/// Notes what an agent did or was refused.
pub(super) fn note(app: &App, message: String) -> Task<Msg> {
    record(app, message, "info", false, None)
}

/// Notes a question that waits for the person.
pub(super) fn request(app: &App, title: String, caller: String) -> Task<Msg> {
    record(app, title, "needs", true, Some(caller))
}
