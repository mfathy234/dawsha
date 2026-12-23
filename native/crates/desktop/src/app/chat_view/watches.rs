//! The bell on a running turn: one desktop notification once it has stayed finished.

use super::{turns_by_row, Msg};
use crate::app::App;
use crate::chat_view_state::WATCH_CONFIRM_MS;
use dawsha_core::ids::SessionId;
use dawsha_status::rules::RuleState;
use dawsha_system::NotificationText;
use iced::Task;

const QUOTE_CHARS: usize = 60;

/// The newest message of the person while the turn it started still runs: the one a bell can sit on.
pub fn watchable(app: &App) -> Option<String> {
    let stretch = app.chat.stretches.last()?;
    let running = app.panes.iter().any(|pane| {
        pane.snapshot.session == stretch.session
            && matches!(pane.activity, Some(RuleState::Working | RuleState::Blocked))
    });
    running.then(|| {
        stretch
            .turns
            .iter()
            .rev()
            .find(|turn| turn.role == "user" && !turn.id.is_empty())
            .map(|turn| turn.id.clone())
    })?
}

/// Tells the person once a watched turn has stayed finished for a moment.
pub(in crate::app) fn check(app: &mut App, now: i64) -> Task<Msg> {
    super::confirm::check(app, now);
    if app.chat.view.watched.is_empty() {
        app.chat.view.busy_at = None;
        return Task::none();
    }
    let Some(session) = app.chat.active_session() else {
        return Task::none();
    };
    let Some(pane) = app.panes.iter().find(|p| p.snapshot.session == session) else {
        return Task::none();
    };
    let running = matches!(pane.activity, Some(RuleState::Working | RuleState::Blocked));
    let since = *app.chat.view.busy_at.get_or_insert(now);
    if running {
        app.chat.view.busy_at = Some(now);
        return Task::none();
    }
    if now - since < WATCH_CONFIRM_MS {
        return Task::none();
    }
    app.chat.view.busy_at = None;
    let watched = std::mem::take(&mut app.chat.view.watched);
    let asked = turns_by_row(app)
        .into_iter()
        .flatten()
        .filter(|turn| watched.contains(&turn.id))
        .map(|turn| turn.text.clone())
        .collect::<Vec<_>>();
    let folder = pane_folder(app, session);
    let agent = app
        .chat
        .active_kind()
        .map_or("The agent", |kind| kind.label());
    let notices: Vec<NotificationText> = asked
        .iter()
        .map(|text| done_text(agent, &folder, text))
        .collect();
    let silent = !app.settings.notification_sound;
    crate::work::perform(
        async move {
            notices
                .iter()
                .try_for_each(|notice| crate::notify_toast::show(notice, silent, session.0, None))
        },
        Msg::Notified,
    )
}

fn pane_folder(app: &App, session: SessionId) -> String {
    app.panes
        .iter()
        .find(|pane| pane.snapshot.session == session)
        .and_then(|pane| pane.launch.as_ref())
        .and_then(|launch| {
            std::path::Path::new(&launch.cwd)
                .file_name()
                .map(|name| name.to_string_lossy().into_owned())
        })
        .unwrap_or_default()
}

/// The desktop notification for a finished turn.
pub fn done_text(agent: &str, project: &str, text: &str) -> NotificationText {
    let flat = text.split_whitespace().collect::<Vec<_>>().join(" ");
    let mut quote: String = flat.chars().take(QUOTE_CHARS).collect();
    if quote.len() < flat.len() {
        quote = format!("{}…", quote.trim_end());
    }
    let place = if project.is_empty() {
        String::new()
    } else {
        format!("{project}: ")
    };
    NotificationText {
        title: format!("{agent} is done"),
        body: format!("{place}\"{quote}\""),
        attribution: String::new(),
    }
}
