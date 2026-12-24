//! The "context is nearly full" notice: once per session each time it passes the line, and only
//! when the person is not looking at it.

use super::{notes_history, App, Layout, Msg};
use crate::services::now_millis;
use dawsha_system::NotificationText;
use iced::Task;
use serde_json::json;

/// The share of the context, in percent, from which a session is nearly full.
const CONTEXT_RED: f64 = 90.0;

const BODY: &str = "Run /compact or start a fresh session.";

pub(super) fn tick(app: &mut App) -> Task<Msg> {
    let mut full = Vec::new();
    for (index, pane) in app.panes.iter().enumerate() {
        let percent = pane
            .agent_session
            .as_ref()
            .and_then(|session| app.live.statuses.get(session))
            .and_then(|status| status.context_percent);
        let session = pane.snapshot.session;
        match percent {
            Some(percent) if percent >= CONTEXT_RED => {
                if !app.live.context_told.contains(&session) {
                    full.push((index, session, percent));
                }
            }
            _ => {
                app.live.context_told.remove(&session);
            }
        }
    }
    let mut tasks = Vec::new();
    for (index, session, percent) in full {
        app.live.context_told.insert(session);
        let shown = matches!(app.layout, Layout::Grid | Layout::Focus | Layout::Panel)
            && app.visible().iter().any(|(at, _)| *at == index);
        if app.window_focused && shown {
            continue;
        }
        let title = format!(
            "{} context is {}% full",
            app.panes[index].name,
            percent.round()
        );
        let project = super::agent_panes::project_of(app, session)
            .map(|folder| crate::cli::project_name(app, &folder));
        notes_history::add(app, |id| {
            let mut entry = json!({
                "id": id,
                "message": title,
                "kind": "info",
                "source": "limit",
                "at": now_millis(),
                "read": false,
                "target": {"type": "pane", "paneId": session.0.to_string()},
            });
            if let Some(project) = &project {
                entry["group"] = json!(project);
            }
            entry
        });
        if app.settings.notify_needs {
            let text = NotificationText {
                title,
                body: BODY.into(),
                attribution: project.unwrap_or_else(|| "Dawsha".into()),
            };
            let sound = app.settings.notification_sound;
            tasks.push(crate::work::perform(
                async move { crate::notify_toast::show(&text, !sound, session.0, None) },
                Msg::Notified,
            ));
        }
    }
    Task::batch(tasks)
}
