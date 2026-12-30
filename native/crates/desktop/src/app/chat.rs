//! The Chat view's messages: opening it, reading the active agent's log off the window's thread every second, typing the
//! composer's text into the active agent, and handing the chat over to another agent pane with its catch-up text.

use super::chat_switch::HANDOVER_DIR;
use super::session::request_for;
use super::{position, App, Layout, Msg};
use crate::chat::{composer_bytes, skill_commands, submit_delay, RowKind, SUBMIT};
use crate::chat_handover::{catch_up_handover, join_handover, Handover};
use crate::chat_log::LogRead;
use crate::pane::Kind;
use crate::services::now_millis;
use dawsha_chat::commands::list_with_skills;
use dawsha_core::ids::SessionId;
use dawsha_core::local_path::is_local;
use dawsha_core::message::Message;
use dawsha_status::rules::RuleState;
use iced::widget::{operation, Id};
use iced::Task;
use std::io::Read;
use std::path::{Path, PathBuf};
use std::time::Instant;

const ATTACHMENTS_MAX: usize = 20;

/// The composer's input id in one pane, so the window can focus it.
pub fn composer_id(session: SessionId) -> Id {
    Id::from(format!("chat-composer-{}", session.0))
}

/// Shows the chat in the focused agent pane, or in the first one.
pub(super) fn open(app: &mut App) -> Task<Msg> {
    let sessions = matches!(app.layout, Layout::Grid | Layout::Focus | Layout::Panel);
    let shown = if sessions && !app.show_settings && app.recording_replay.is_none() {
        Task::none()
    } else {
        let back = if sessions { app.layout } else { Layout::Grid };
        super::update(app, Msg::SetLayout(back))
    };
    let focused = app
        .panes
        .get(app.focused)
        .map(|pane| (app.focused, pane.kind));
    let first = app
        .panes
        .iter()
        .enumerate()
        .find(|(_, pane)| pane.kind.agent().is_some())
        .map(|(index, pane)| (index, pane.kind));
    let Some((index, kind)) = focused.filter(|(_, kind)| kind.agent().is_some()).or(first) else {
        app.status = "Start Claude Code, Codex or Antigravity to open the chat.".into();
        return shown;
    };
    let session = app.panes[index].snapshot.session;
    app.focused = index;
    let chat = app.chat.ensure(session);
    chat.start(session, kind);
    chat.shown = true;
    app.chat.select(Some(session));
    let read = Task::batch([
        super::chat_memory::hydrate(app, session),
        read_active(app),
        commands_for_active(app),
        operation::focus(composer_id(session)),
    ]);
    Task::batch([shown, super::chat_panes::tagged(session, read)])
}

/// Reads the active agent's log, unless a read is already running or nothing takes the composer.
pub(super) fn read_active(app: &mut App) -> Task<Msg> {
    if app.chat.loading {
        return Task::none();
    }
    let Some(stretch) = app.chat.stretches.last() else {
        return Task::none();
    };
    let (session, part) = (stretch.session, stretch.part);
    let Some(pane) = app
        .panes
        .iter()
        .find(|pane| pane.snapshot.session == session)
    else {
        return Task::none();
    };
    let request = request_for(pane);
    let of = pane.agent_session.clone();
    app.chat.read_seq = pane.snapshot.seq;
    app.chat.loading = true;
    let homes = app.locations.sessions.clone();
    let cached_images = app.chat.image_cache(session);
    let image_start = (app.chat.image_count_total > 0).then_some(app.chat.image_window_start);
    crate::work::perform(
        async move {
            crate::chat_log::read_log_with_cache(
                homes.as_ref(),
                request,
                part,
                &cached_images,
                image_start,
            )
        },
        move |result| Msg::ChatRead(session, of.clone(), result),
    )
}

/// Lists the slash commands and skills the active agent offers, off the window's thread.
pub(super) fn commands_for_active(app: &App) -> Task<Msg> {
    let Some(session) = app.chat.active_session() else {
        return Task::none();
    };
    let Some(pane) = app
        .panes
        .iter()
        .find(|pane| pane.snapshot.session == session)
    else {
        return Task::none();
    };
    let Some(agent) = pane.kind.agent() else {
        return Task::none();
    };
    let folder = pane
        .launch
        .as_ref()
        .map(|launch| PathBuf::from(&launch.cwd))
        .unwrap_or_default();
    let (user_root, skills) = (
        app.locations
            .skills
            .as_ref()
            .map(|skills| match agent {
                "codex" => skills.homes.codex.clone(),
                _ => skills.homes.claude.clone(),
            })
            .unwrap_or_default(),
        app.panel
            .skills
            .entries
            .as_deref()
            .map(skill_commands)
            .unwrap_or_default(),
    );
    crate::work::perform(
        async move { list_with_skills(agent, &folder, &user_root, &skills) },
        Msg::ChatCommands,
    )
}

/// The read of the active agent's log finished: the chat shows what it holds, or why it could not be read.
pub(super) fn read_done(
    app: &mut App,
    session: SessionId,
    of: Option<&str>,
    result: Result<LogRead, String>,
) -> Task<Msg> {
    let now = position(app, session).map(|at| app.panes[at].agent_session.as_deref());
    if now.is_some_and(|now| now != of) {
        // The pane was matched to another session while its old log was read.
        app.chat.loading = false;
        app.chat.loaded_at = None;
        return read_active(app);
    }
    match result {
        Ok(mut read) => {
            if app.chat.active_session() == Some(session) && app.chat.holds(&mut read) {
                app.chat.loading = false;
                app.chat.loaded_at = Some(std::time::Instant::now());
                let waiting = app.chat.compose.sent.len();
                super::chat_sent::settle(app, std::time::Instant::now());
                app.redraw.main |= app.chat.compose.sent.len() != waiting;
                return super::turns::read(app);
            }
            app.redraw.main = true;
            app.chat.read_shown = true;
            if app.chat.active_session() == Some(session) {
                app.chat.compose.background = read.background;
                app.chat.compose.logged = read.ask.map(|ask| (session, ask));
                app.chat.compose.plan = read.plan;
            }
            app.chat.apply_prepared_read(
                session,
                read.turns,
                read.todo,
                read.images,
                read.image_start,
            );
            super::chat_sent::settle(app, std::time::Instant::now());
            if app.chat.active_session() == Some(session) {
                let turns = super::turns::read(app);
                let diagrams = super::chat_view::draw_diagrams(app);
                return Task::batch([turns, diagrams, super::chat_view::follow(app)]);
            }
        }
        Err(error) => {
            app.chat.loading = false;
            if app.chat.active_session() == Some(session) && app.chat.error.as_ref() != Some(&error)
            {
                app.redraw.main = true;
                app.chat.error = Some(error);
            }
        }
    }
    Task::none()
}

/// The composer's text changed.
pub(super) fn draft(app: &mut App, text: String) {
    app.chat.set_draft(&text);
}

/// Loads a different bounded image window when the person scrolls the transcript.
pub(super) fn scrolled(app: &mut App, fraction: f32) -> Task<Msg> {
    if app.chat.loading || app.chat.image_count_total <= crate::chat::CHAT_IMAGE_CACHE_MAX {
        return Task::none();
    }
    let available = app
        .chat
        .image_count_total
        .saturating_sub(crate::chat::CHAT_IMAGE_CACHE_MAX);
    let position = f64::from(fraction.clamp(0.0, 1.0));
    let mut bucket = 0_u8;
    for candidate in 1_u8..=24 {
        if f64::from(candidate) / 24.0 <= position {
            bucket = candidate;
        } else {
            break;
        }
    }
    let start = available.saturating_mul(usize::from(bucket)) / 24;
    if start == app.chat.image_window_start {
        return Task::none();
    }
    app.chat.image_window_start = start;
    app.chat.loaded_at = None;
    read_active(app)
}

/// Picks one supported image and reads it only after its resolved path and size have been checked.
pub(super) fn pick_image(app: &mut App) -> Task<Msg> {
    let Some(session) = app.chat.active_session() else {
        return Task::none();
    };
    let Some(pane) = app
        .panes
        .iter()
        .find(|pane| pane.snapshot.session == session)
    else {
        return Task::none();
    };
    let Some(folder) = pane.launch.as_ref().map(|launch| launch.cwd.clone()) else {
        app.chat.error = Some("The project folder is not ready for image attachments.".into());
        return Task::none();
    };
    app.chat.attachment_request = app.chat.attachment_request.saturating_add(1);
    let request = app.chat.attachment_request;
    crate::work::perform(
        async move {
            let Some(file) = rfd::AsyncFileDialog::new()
                .set_title("Attach an image")
                .add_filter("Images", &["png", "jpg", "jpeg", "gif", "webp", "bmp"])
                .pick_file()
                .await
            else {
                return Ok(None);
            };
            let path = file.path().to_path_buf();
            check_image_attachment(&folder, &path).map(Some)
        },
        move |result| Msg::ChatImagePicked(session, request, result),
    )
}

pub fn check_image_attachment(
    folder: &str,
    path: &Path,
) -> Result<crate::chat::ChatAttachment, String> {
    if !is_local(path) || !is_local(Path::new(folder)) {
        return Err("Network image paths are not allowed in Chat.".into());
    }
    std::fs::canonicalize(folder)
        .map_err(|error| format!("Could not open the project folder: {error}"))?;
    let resolved = std::fs::canonicalize(path)
        .map_err(|error| format!("Could not open the selected image: {error}"))?;
    if !is_local(&resolved) {
        return Err("Network image paths are not allowed in Chat.".into());
    }
    let metadata = std::fs::metadata(&resolved)
        .map_err(|error| format!("Could not check the selected image: {error}"))?;
    if metadata.len() > dawsha_chat::images::MAX_IMAGE_BYTES {
        return Err("The image is too large for Chat.".into());
    }
    let mut file = std::fs::File::open(&resolved)
        .map_err(|error| format!("Could not read the selected image: {error}"))?;
    let mut bytes = Vec::new();
    let limit = dawsha_chat::images::MAX_IMAGE_BYTES.saturating_add(1);
    file.by_ref()
        .take(limit)
        .read_to_end(&mut bytes)
        .map_err(|error| format!("Could not read the selected image: {error}"))?;
    let byte_count = u64::try_from(bytes.len())
        .map_err(|_| "The image size could not be checked.".to_string())?;
    if byte_count > dawsha_chat::images::MAX_IMAGE_BYTES {
        return Err("The image is too large for Chat.".into());
    }
    dawsha_chat::images::validate(&resolved)
        .map_err(|error| format!("The selected file is not a supported image: {error}"))?;
    Ok(crate::chat::ChatAttachment {
        path: plain_path(&resolved),
        image: Some(iced::widget::image::Handle::from_bytes(bytes)),
    })
}

fn plain_path(path: &Path) -> String {
    let text = path.to_string_lossy();
    if let Some(unc) = text.strip_prefix(r"\\?\UNC\") {
        return format!(r"\\{unc}");
    }
    text.strip_prefix(r"\\?\").unwrap_or(&text).to_string()
}

/// A file that is not a picture only has its path typed: it is checked, never read.
pub fn check_file_attachment(path: &Path) -> Result<crate::chat::ChatAttachment, String> {
    const REFUSED: &str = "Network files are not allowed in Chat.";
    if !is_local(path) {
        return Err(REFUSED.into());
    }
    let resolved = std::fs::canonicalize(path)
        .map_err(|error| format!("Could not open the dropped file: {error}"))?;
    if !is_local(&resolved) {
        return Err(REFUSED.into());
    }
    if !resolved.is_file() {
        return Err("Only files can be attached.".into());
    }
    Ok(crate::chat::ChatAttachment {
        path: plain_path(&resolved),
        image: None,
    })
}

fn is_picture(path: &Path) -> bool {
    path.extension()
        .and_then(|extension| extension.to_str())
        .is_some_and(|extension| {
            ["png", "jpg", "jpeg", "gif", "webp", "bmp"]
                .contains(&extension.to_ascii_lowercase().as_str())
        })
}

/// Checks a dropped or pasted file off the window thread; a picture gets the same checks as the picker.
pub(super) fn attach_path(app: &mut App, path: PathBuf) -> Task<Msg> {
    if !app.chat.shown {
        return Task::none();
    }
    let Some(session) = app.chat.active_session() else {
        return Task::none();
    };
    // Several files dropped together each come alone, so a drop keeps the request the box is on.
    let request = app.chat.attachment_request;
    if !is_picture(&path) {
        return crate::work::perform(
            async move { check_file_attachment(&path).map(Some) },
            move |result| Msg::ChatImagePicked(session, request, result),
        );
    }
    let Some(folder) = app
        .panes
        .iter()
        .find(|pane| pane.snapshot.session == session)
        .and_then(|pane| pane.launch.as_ref())
        .map(|launch| launch.cwd.clone())
    else {
        app.chat.error = Some("The project folder is not ready for image attachments.".into());
        return Task::none();
    };
    crate::work::perform(
        async move { check_image_attachment(&folder, &path).map(Some) },
        move |result| Msg::ChatImagePicked(session, request, result),
    )
}

/// Keeps a captured picture with the session that requested it.
pub(super) fn snap_captured(app: &mut App, session: SessionId, path: PathBuf) -> Task<Msg> {
    let Some(pane) = app
        .panes
        .iter()
        .find(|pane| pane.snapshot.session == session)
    else {
        app.status = "The session for that picture is no longer here.".into();
        return snap_notice(app, app.status.clone(), Some(session));
    };
    let Some(folder) = pane.launch.as_ref().map(|launch| launch.cwd.clone()) else {
        app.status = "The project folder is not ready for image attachments.".into();
        return snap_notice(app, app.status.clone(), Some(session));
    };
    crate::work::perform(
        async move { check_image_attachment(&folder, &path) },
        move |result| Msg::SnapChatImagePicked(session, result),
    )
}

pub(super) fn snap_image_picked(
    app: &mut App,
    session: SessionId,
    result: Result<crate::chat::ChatAttachment, String>,
) -> Task<Msg> {
    let attachment = match result {
        Ok(attachment) => attachment,
        Err(_) => {
            app.status = "This window does not allow pictures.".into();
            return snap_notice(app, app.status.clone(), Some(session));
        }
    };
    if app.chat.active_session() == Some(session) {
        if app.chat.attachments.len() >= ATTACHMENTS_MAX {
            app.chat.error = Some("Chat can attach up to 20 files at a time.".into());
            app.status = "Chat can attach up to 20 files at a time.".into();
            return snap_notice(app, app.status.clone(), Some(session));
        } else if !app
            .chat
            .attachments
            .iter()
            .any(|current| current.path == attachment.path)
        {
            app.chat.attachments.push(attachment);
        }
    } else {
        let pending = app.chat.snap_attachments.entry(session).or_default();
        if pending.len() >= ATTACHMENTS_MAX {
            app.status = "Chat can attach up to 20 files at a time.".into();
            return snap_notice(app, app.status.clone(), Some(session));
        } else if !pending
            .iter()
            .any(|current| current.path == attachment.path)
        {
            pending.push(attachment);
        }
    }
    let title = app
        .panes
        .iter()
        .find(|pane| pane.snapshot.session == session)
        .map_or_else(|| "session".to_owned(), |pane| pane.name.clone());
    app.status = format!("Picture added to {title}");
    snap_notice(app, app.status.clone(), Some(session))
}

/// Shows a quiet Windows notice without taking focus from the program that was captured.
pub(super) fn snap_notice(_app: &App, message: String, session: Option<SessionId>) -> Task<Msg> {
    let id = session.map_or(0, |session| session.0);
    crate::work::perform(
        async move {
            crate::notify_toast::show(
                &dawsha_system::NotificationText {
                    title: "Dawsha".into(),
                    body: message,
                    attribution: String::new(),
                },
                true,
                id,
                None,
            )
        },
        Msg::Notified,
    )
}

/// Reads clipboard image data on a worker, then sends the saved image through normal attachment checks.
pub(super) fn paste_image() -> Task<Msg> {
    crate::work::perform(
        async move { crate::clipboard_image::copied_or_image() },
        Msg::ChatClipboardImage,
    )
}

/// Routes a clipboard image through the same path checks used for picker and dropped files.
pub(super) fn clipboard_image(app: &mut App, result: Result<Vec<PathBuf>, String>) -> Task<Msg> {
    match result {
        Ok(paths) => Task::batch(paths.into_iter().map(|path| attach_path(app, path))),
        Err(error) => {
            app.chat.error = Some(error);
            Task::none()
        }
    }
}

/// Runs a transcript image action off the window thread using the retained image bytes.
pub(super) fn image_action(
    app: &mut App,
    session: SessionId,
    turn_index: usize,
    image_index: usize,
    action: crate::chat::ChatImageAction,
) -> Task<Msg> {
    let Some(bytes) = app.chat.image_bytes(session, turn_index, image_index) else {
        app.status = "Image not available".into();
        return Task::none();
    };
    let source = app
        .chat
        .stretches
        .iter()
        .find(|stretch| stretch.session == session)
        .and_then(|stretch| stretch.turns.get(turn_index))
        .and_then(|turn| turn.image_paths.get(image_index))
        .map(PathBuf::from);
    let project = app
        .panes
        .iter()
        .find(|pane| pane.snapshot.session == session)
        .and_then(|pane| pane.launch.as_ref())
        .map(|launch| PathBuf::from(&launch.cwd));
    crate::work::perform(
        async move { crate::chat_image_action::run(action, bytes, source, project) },
        Msg::ChatImageActionDone,
    )
}

/// Opens one retained image in Chat's large view.
pub(super) fn open_lightbox(
    app: &mut App,
    session: SessionId,
    turn_index: usize,
    image_index: usize,
) {
    if app
        .chat
        .image_bytes(session, turn_index, image_index)
        .is_some()
    {
        app.chat.lightbox = Some(crate::chat::ChatLightbox {
            session,
            turn_index,
            image_index,
        });
    } else {
        app.status = "Image not available".into();
    }
}

/// Closes Chat's large image view.
pub(super) fn close_lightbox(app: &mut App) {
    app.chat.lightbox = None;
}

/// Moves the large image view through images in the same message.
pub(super) fn step_lightbox(app: &mut App, direction: i8) {
    let Some(mut lightbox) = app.chat.lightbox else {
        return;
    };
    let count = app
        .chat
        .stretches
        .iter()
        .find(|stretch| stretch.session == lightbox.session)
        .and_then(|stretch| stretch.turns.get(lightbox.turn_index))
        .map_or(0, |turn| turn.image_data.len());
    if count == 0 {
        app.chat.lightbox = None;
        return;
    }
    lightbox.image_index = if direction < 0 {
        if lightbox.image_index == 0 {
            count - 1
        } else {
            lightbox.image_index - 1
        }
    } else {
        (lightbox.image_index + 1) % count
    };
    app.chat.lightbox = Some(lightbox);
}

pub(super) fn image_picked(
    app: &mut App,
    session: SessionId,
    request: u64,
    result: Result<Option<crate::chat::ChatAttachment>, String>,
) {
    if app.chat.active_session() != Some(session) || app.chat.attachment_request != request {
        return;
    }
    match result {
        Ok(Some(attachment)) => {
            if app.chat.attachments.len() >= ATTACHMENTS_MAX {
                app.chat.error = Some("Chat can attach up to 20 files at a time.".into());
            } else if !app
                .chat
                .attachments
                .iter()
                .any(|current| current.path == attachment.path)
            {
                app.chat.attachments.push(attachment);
            }
        }
        Ok(None) => {}
        Err(error) => app.chat.error = Some(error),
    }
}

pub(super) fn remove_image(app: &mut App, path: &str) {
    app.chat
        .attachments
        .retain(|attachment| attachment.path != path);
}

/// Picks a slash command from the suggestions: the composer holds it, ready for the rest of the message.
pub(super) fn pick(app: &mut App, name: &str) {
    app.chat.set_draft(&format!("/{name} "));
}

/// Types the composer's text into the active agent and presses Enter once the agent is ready for it.
pub(super) fn send(app: &mut App) -> Task<Msg> {
    if crate::saved_prompts::text_to_save(&app.chat.draft).is_some() {
        return super::saved_prompts::apply(app, super::saved_prompts::SavedMsg::AskSave);
    }
    let Some(session) = app.chat.active_session() else {
        return Task::none();
    };
    let Some(index) = position(app, session) else {
        app.chat.error = Some("The agent for this chat is gone.".into());
        return Task::none();
    };
    let pane = &app.panes[index];
    let other = super::chat_switch::elsewhere(app, &app.chat.draft);
    if pane.ended() && other.is_none() {
        app.chat.error = Some(format!("{} has ended. Pick a model.", pane.name));
        return Task::none();
    }
    let ended = pane.ended();
    let kind = pane.kind;
    let waiting = starting(pane);
    super::chat_dock::look(app, chrono::Utc::now().timestamp_millis());
    let pane = &app.panes[index];
    if !ended && (app.chat.compose.screen.blocked() || super::pr_watch::asks_approval(pane)) {
        app.status = format!(
            "“{}” is waiting for an answer. Your text is kept.",
            pane.name
        );
        return Task::none();
    }
    let mut text = String::new();
    for attachment in &app.chat.attachments {
        if attachment.path.contains(['"', '\r', '\n']) {
            app.chat.error = Some("File paths cannot contain quotes or line breaks.".into());
            return Task::none();
        }
        if kind == Kind::Shell || attachment.path.chars().any(char::is_whitespace) {
            text.push('"');
            text.push_str(&attachment.path);
            text.push('"');
        } else {
            text.push_str(&attachment.path);
        }
        text.push(' ');
    }
    let quote_items = app
        .chat
        .quotes
        .get(&session)
        .map_or(&[][..], |quotes| quotes.items.as_slice());
    let quoted = if quote_items.is_empty() {
        String::new()
    } else {
        match crate::quotes::message(quote_items) {
            Ok(message) => message,
            Err(error) => {
                app.chat.error = Some(error.into());
                return Task::none();
            }
        }
    };
    if !quote_items.is_empty()
        && app.chat.draft.trim().is_empty()
        && app.chat.attachments.is_empty()
        && !quote_items
            .iter()
            .any(|quote| !quote.comment.trim().is_empty())
    {
        app.chat.error = Some("Add a comment before sending quotes on their own.".into());
        return Task::none();
    }
    if !quoted.is_empty() {
        text.push_str(&quoted);
        if !app.chat.draft.trim().is_empty() {
            text.push_str("\n\n");
        }
    }
    text.push_str(&app.chat.draft);
    if composer_bytes(&text).is_none() {
        return Task::none();
    }
    let working =
        app.chat.compose.screen.working && !app.chat.draft.trim_start().starts_with(['/', '!']);
    let sent = app.chat.draft.clone();
    let sent = if quoted.is_empty() {
        sent
    } else if sent.trim().is_empty() {
        quoted
    } else {
        format!("{quoted}\n\n{sent}")
    };
    app.chat.compose.remember(session, &sent);
    app.chat.set_draft("");
    let attachments = std::mem::take(&mut app.chat.attachments);
    if let Some(quotes) = app.chat.quotes.get_mut(&session) {
        quotes.clear();
    }
    app.chat.error = None;
    if let Some(to) = other {
        return super::chat_switch::hold(app, to, text, sent, attachments, false);
    }
    if working || waiting {
        app.chat.compose.queue(session, text, None);
        return Task::none();
    }
    let Some(bytes) = type_message(app, session, &text) else {
        return Task::none();
    };
    super::chat_sent::note(app, session, &text);
    super::when_done::typed(app, session, &bytes);
    if kind == Kind::Codex {
        let confirm = super::chat_view::confirm::Confirm::new(session, text.clone());
        app.chat.view.confirm = Some(confirm);
    }
    super::turns::snapshot_then_submit(app, session, kind, &text)
}

/// The pause between typing a message into this kind of agent and pressing Enter.
pub(super) fn submit_delay_of(kind: Kind) -> std::time::Duration {
    submit_delay(kind)
}

/// Presses Enter in the agent's terminal after its delay; the delay lets the agent take the text as one message.
pub(super) fn submit_later(session: SessionId, kind: Kind) -> Task<Msg> {
    let delay = submit_delay(kind);
    crate::work::perform(
        async move {
            std::thread::sleep(delay);
            session
        },
        Msg::ChatSubmit,
    )
}

/// The Enter that sends what was typed.
pub(super) fn submit(app: &mut App, session: SessionId) {
    let Some(pane) = app
        .panes
        .iter()
        .find(|pane| pane.snapshot.session == session && !pane.ended())
    else {
        return;
    };
    // A question may have come up since the text was typed, and this Enter would answer it.
    if super::pr_watch::asks_now(pane) {
        app.status = format!(
            "{} is waiting for your approval. Your text is in its prompt, not sent.",
            pane.name
        );
        let watched = app.chat.view.confirm.as_ref();
        if watched.is_some_and(|confirm| confirm.session == session) {
            app.chat.view.confirm = None;
        }
        return;
    }
    app.send(Message::Input {
        session,
        bytes: SUBMIT.to_vec(),
    });
    super::chat_view::confirm::entered(app, session);
}

/// Opens Explorer on the last handover transcript, when one was written.
pub(super) fn reveal_handover(app: &App) -> Task<Msg> {
    let Some(path) = app.chat.handover_file.clone() else {
        return Task::none();
    };
    crate::work::perform(
        async move {
            let allowed_root = std::env::temp_dir()
                .join(HANDOVER_DIR)
                .canonicalize()
                .map_err(|error| format!("Could not find the handover folder: {error}"))?;
            let resolved = std::fs::canonicalize(&path)
                .map_err(|error| format!("Could not find the handover transcript: {error}"))?;
            if !resolved.starts_with(&allowed_root) {
                return Err("The handover transcript is outside its allowed folder.".into());
            }
            crate::explorer::select(&resolved)
        },
        Msg::Notified,
    )
}

pub(super) fn build_handover(app: &App, to: SessionId, kind: Kind) -> Handover {
    let project = app
        .panes
        .iter()
        .find(|pane| pane.snapshot.session == to)
        .and_then(|pane| pane.launch.as_ref())
        .and_then(|launch| {
            PathBuf::from(&launch.cwd)
                .file_name()
                .map(|n| n.to_string_lossy().into_owned())
        })
        .unwrap_or_default();
    match app.chat.missed_rows(to) {
        Some(missed) => {
            let own = app.chat.stretches.iter().rev().find(|s| s.session == to);
            let own = own.and_then(|s| s.model.as_deref()).unwrap_or(kind.label());
            let mut others: Vec<String> = Vec::new();
            for row in missed
                .iter()
                .filter(|row| row.kind == RowKind::Reply && row.who != own)
            {
                if !others.contains(&row.who) {
                    others.push(row.who.clone());
                }
            }
            catch_up_handover(&missed, &others)
        }
        None => join_handover(&project, &app.chat.rows()),
    }
}

/// How long an idle agent's log is left alone.
const IDLE_EVERY: std::time::Duration = std::time::Duration::from_secs(5);

/// A log is read every second while its agent writes, and rarely once its screen stands still.
fn read_due(app: &App, now: Instant) -> bool {
    if !app.chat.refresh_due(now) {
        return false;
    }
    let pane = app
        .chat
        .active_session()
        .and_then(|session| position(app, session))
        .map(|at| &app.panes[at]);
    let moved = pane.is_some_and(|pane| {
        pane.activity == Some(RuleState::Working) || pane.snapshot.seq != app.chat.read_seq
    });
    moved
        || app
            .chat
            .loaded_at
            .is_none_or(|at| now.duration_since(at) >= IDLE_EVERY)
}

/// Whether a chat that is not on screen still has something to finish.
fn unfinished(app: &App, session: SessionId) -> bool {
    app.chat.of(session).is_some_and(|chat| {
        !chat.compose.pending.is_empty()
            || chat.next.is_some()
            || chat.view.confirm.is_some()
            || !chat.view.watched.is_empty()
    })
}

/// Looks after every chat on screen. A hidden one reads and lays out nothing unless it has something left to finish.
pub(super) fn refresh(app: &mut App, now: Instant) -> Task<Msg> {
    super::chat_memory::tick(app, now);
    let before = app.chat.selected();
    let mut tasks = Vec::new();
    for session in app.chat.sessions() {
        let on_screen = app.chat_on_screen(session);
        if let Some(chat) = app.chat.of_mut(session).filter(|_| !on_screen) {
            chat.read_shown = false;
        }
        if !on_screen && !unfinished(app, session) {
            continue;
        }
        app.chat.select(Some(session));
        let mut own = vec![
            super::chat_view::check_watches(app, now_millis()),
            super::chat_dock::tick(app, now),
            super::chat_switch::advance(app),
        ];
        if on_screen {
            own.push(super::chat_memory::hydrate(app, session));
            if read_due(app, now) {
                own.push(read_active(app));
            }
        }
        tasks.push(super::chat_panes::tagged(session, Task::batch(own)));
    }
    app.chat.select(before);
    Task::batch(tasks)
}

/// Types a message into an agent. Several lines go in as one paste, so they keep their breaks.
pub(super) fn type_message(app: &mut App, session: SessionId, text: &str) -> Option<Vec<u8>> {
    let bytes = composer_bytes(text)?;
    let lines: String = text
        .replace("\r\n", "\n")
        .replace('\r', "\n")
        .chars()
        .filter(|c| *c == '\n' || !c.is_control())
        .collect();
    let lines = lines.trim();
    if lines.contains('\n') {
        app.send(Message::PasteText {
            session,
            text: lines.to_string(),
        });
    } else {
        app.send(Message::Input {
            session,
            bytes: bytes.clone(),
        });
    }
    Some(bytes)
}

/// Whether the agent has drawn nothing yet.
pub(crate) fn starting(pane: &crate::pane::Pane) -> bool {
    pane.kind.agent().is_some()
        && pane.activity.is_none()
        && pane.snapshot.seq == 0
        && pane
            .snapshot
            .lines
            .iter()
            .all(|line| line.trim().is_empty())
}
