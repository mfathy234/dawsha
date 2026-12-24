//! Every paste into a terminal: clipboard text, a clip, dropped paths and the path of a pasted image.

use super::{App, Msg};
use crate::pane::Pane;
use dawsha_core::ids::SessionId;
use dawsha_core::message::Message;
use iced::Task;

/// Where a paste goes now: the focused pane's drawer when it has the keyboard, else the pane; none once it ended.
pub(super) fn target(app: &App) -> Option<SessionId> {
    let pane = app.panes.get(app.focused)?;
    if Pane::ended(pane) {
        return None;
    }
    Some(super::drawer::input_target(app).unwrap_or(pane.snapshot.session))
}

pub(super) fn focused(app: &mut App, text: String) -> Task<Msg> {
    let Some(session) = target(app) else {
        return Task::none();
    };
    if let Some(pane) = app.panes.get_mut(app.focused) {
        pane.selection = None;
    }
    into(app, session, text);
    Task::none()
}

/// Pasting counts as the person typing. A supervisor from before pastes joins the lines instead.
pub(super) fn into(app: &mut App, session: SessionId, text: String) {
    if text.is_empty() {
        return;
    }
    super::when_done::typed(app, session, text.as_bytes());
    let message = if app.term.pastes {
        Message::Paste { session, text }
    } else {
        Message::PasteText { session, text }
    };
    app.send(message);
}

/// The clipboard had no text: an image there is saved and its path typed, with no Enter.
pub(super) fn image(app: &App) -> Task<Msg> {
    let Some(session) = target(app) else {
        return Task::none();
    };
    crate::work::perform(
        async { crate::clipboard_image::save_clipboard_image() },
        move |saved| Msg::PastedImage(session, saved),
    )
}

pub(super) fn image_saved(
    app: &mut App,
    session: SessionId,
    saved: Result<Option<std::path::PathBuf>, String>,
) {
    let path = match saved {
        Ok(Some(path)) => path,
        Ok(None) => return,
        Err(error) => {
            app.status = error;
            return;
        }
    };
    let agent_pane = app.panes.iter().any(|pane| {
        pane.snapshot.session == session && pane.kind.agent().is_some() && !pane.ended()
    });
    let text = crate::file_drop::drop_paste_text_for_paths(
        &[path.to_string_lossy().into_owned()],
        !agent_pane,
        super::files::shell_syntax(app.settings.shell.as_deref()),
    );
    into(app, session, text);
}
