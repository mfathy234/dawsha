//! The Chat view's messages: opening it, reading the active agent's log off the window's thread every second, typing the
//! composer's text into the active agent, and handing the chat over to another agent pane with its catch-up text.

use super::session::request_for;
use super::{position, App, Layout, Msg};
use crate::chat::{composer_bytes, skill_commands, submit_delay, RowKind, SUBMIT};
use crate::chat_handover::{
    catch_up_handover, delivery, divider_text, join_handover, pointer_prompt, write_handover,
    Delivery, Handover,
};
use crate::chat_log::{read_log, LogRead};
use crate::pane::Kind;
use crate::services::now_millis;
use dawsha_chat::commands::list_with_skills;
use dawsha_core::ids::SessionId;
use dawsha_core::local_path::is_local;
use dawsha_core::message::Message;
use iced::widget::{operation, Id};
use iced::Task;
use std::io::Read;
use std::path::{Path, PathBuf};
use std::time::Instant;

/// The folder handover files are written to.
const HANDOVER_DIR: &str = "dawsha-relay";
const ATTACHMENTS_MAX: usize = 20;

/// The composer's input id, so the window can focus it when the chat opens.
pub fn composer_id() -> Id {
    Id::new("chat-composer")
}

/// Opens the chat on the focused agent pane (or the first agent pane); with no agent pane, the window goes back to the grid.
pub(super) fn open(app: &mut App) -> Task<Msg> {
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
        app.layout = Layout::Grid;
        app.status = "Start Claude Code, Codex or Antigravity to open the chat.".into();
        return Task::none();
    };
    let session = app.panes[index].snapshot.session;
    app.chat.start(session, kind);
    app.focused = index;
    Task::batch([
        read_active(app),
        commands_for_active(app),
        operation::focus(composer_id()),
    ])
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
    app.chat.loading = true;
    let homes = app.locations.sessions.clone();
    let cached_images = app.chat.image_cache(session);
    let image_start = (app.chat.image_count_total > 0).then_some(app.chat.image_window_start);
    Task::perform(
        async move {
            crate::chat_log::read_log_with_cache(
                homes.as_ref(),
                request,
                part,
                &cached_images,
                image_start,
            )
        },
        move |result| Msg::ChatRead(session, result),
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
    Task::perform(
        async move { list_with_skills(agent, &folder, &user_root, &skills) },
        Msg::ChatCommands,
    )
}

/// The read of the active agent's log finished: the chat shows what it holds, or why it could not be read.
pub(super) fn read_done(
    app: &mut App,
    session: SessionId,
    result: Result<LogRead, String>,
) -> Task<Msg> {
    match result {
        Ok(read) => {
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
            if app.chat.active_session() == Some(session) {
                let turns = super::turns::read(app);
                let diagrams = super::chat_view::draw_diagrams(app);
                return Task::batch([turns, diagrams, super::chat_view::follow(app)]);
            }
        }
        Err(error) => {
            app.chat.loading = false;
            if app.chat.active_session() == Some(session) {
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
    Task::perform(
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
    if app.layout != super::Layout::Chat {
        return Task::none();
    }
    let Some(session) = app.chat.active_session() else {
        return Task::none();
    };
    // Several files dropped together each come alone, so a drop keeps the request the box is on.
    let request = app.chat.attachment_request;
    if !is_picture(&path) {
        return Task::perform(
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
    Task::perform(
        async move { check_image_attachment(&folder, &path).map(Some) },
        move |result| Msg::ChatImagePicked(session, request, result),
    )
}

/// Reads clipboard image data on a worker, then sends the saved image through normal attachment checks.
pub(super) fn paste_image() -> Task<Msg> {
    Task::perform(
        async move { crate::clipboard_image::save_clipboard_image() },
        Msg::ChatClipboardImage,
    )
}

/// Routes a clipboard image through the same path checks used for picker and dropped files.
pub(super) fn clipboard_image(app: &mut App, result: Result<Option<PathBuf>, String>) -> Task<Msg> {
    match result {
        Ok(Some(path)) => attach_path(app, path),
        Ok(None) => Task::none(),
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
    Task::perform(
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
    if pane.ended() {
        app.chat.error = Some(format!("{} has ended. Switch to another agent.", pane.name));
        return Task::none();
    }
    let kind = pane.kind;
    if app.chat.compose.screen.blocked() || super::pr_watch::asks_approval(pane) {
        app.status = format!("{} is waiting for an answer. Your text is kept.", pane.name);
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
    text.push_str(&app.chat.draft);
    let Some(bytes) = composer_bytes(&text) else {
        return Task::none();
    };
    let working =
        app.chat.compose.screen.working && !app.chat.draft.trim_start().starts_with(['/', '!']);
    app.chat.compose.remember(session, &app.chat.draft);
    app.chat.set_draft("");
    app.chat.attachments.clear();
    app.chat.error = None;
    super::when_done::typed(app, session, &bytes);
    if working {
        app.chat.compose.queue(session, text, None);
        return Task::none();
    }
    app.send(Message::Input { session, bytes });
    if kind == Kind::Codex {
        app.chat.view.confirm = Some(super::chat_view::confirm::Confirm::new(session, text));
    }
    super::turns::snapshot_then_submit(app, session, kind)
}

/// The pause between typing a message into this kind of agent and pressing Enter.
pub(super) fn submit_delay_of(kind: Kind) -> std::time::Duration {
    submit_delay(kind)
}

/// Presses Enter in the agent's terminal after its delay; the delay lets the agent take the text as one message.
pub(super) fn submit_later(session: SessionId, kind: Kind) -> Task<Msg> {
    let delay = submit_delay(kind);
    Task::perform(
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

/// Starts handing the chat over to another agent pane: its log is read first, to know which part of it is the new stretch.
pub(super) fn begin_switch(app: &mut App, to: SessionId) -> Task<Msg> {
    if app.chat.switching || app.chat.active_session() == Some(to) {
        return Task::none();
    }
    let Some(pane) = app.panes.iter().find(|pane| pane.snapshot.session == to) else {
        return Task::none();
    };
    if pane.kind.agent().is_none() || pane.ended() {
        app.chat.error = Some(format!(
            "{} is not an agent that can take the chat.",
            pane.name
        ));
        return Task::none();
    }
    let request = request_for(pane);
    app.chat.compose.menu = None;
    app.chat.compose.preview = None;
    app.chat.switching = true;
    app.chat.switch_request = app.chat.switch_request.saturating_add(1);
    let switch_request = app.chat.switch_request;
    let homes = app.locations.sessions.clone();
    Task::perform(
        async move { read_log(homes.as_ref(), request, None) },
        move |result| Msg::ChatSwitched(to, switch_request, result),
    )
}

/// The target's log is read: the handover is built and typed in, then the chat moves to that agent.
pub(super) fn finish_switch(
    app: &mut App,
    to: SessionId,
    request: u64,
    result: Result<LogRead, String>,
) -> Task<Msg> {
    if app.layout != Layout::Chat || !app.chat.switching || app.chat.switch_request != request {
        return Task::none();
    }
    let read = match result {
        Ok(read) => read,
        Err(error) => {
            app.chat.switching = false;
            app.chat.error = Some(format!("The chat could not be handed over: {error}"));
            return Task::none();
        }
    };
    let Some(index) = position(app, to) else {
        app.chat.switching = false;
        return Task::none();
    };
    let kind = app.panes[index].kind;
    let handover = build_handover(app, to, kind);
    if delivery(&handover) == Delivery::Inline {
        return complete_switch(app, to, read, handover.clone(), handover.text.clone(), None);
    }
    let name = format!(
        "handover-{}-{}.md",
        app.chat.active_session().map_or(0, |session| session.0),
        now_millis()
    );
    let relay = app
        .chat
        .relay_id
        .clone()
        .unwrap_or_else(|| format!("session-{}", to.0));
    let folder = std::env::temp_dir().join(HANDOVER_DIR);
    let text = handover.text.clone();
    Task::perform(
        async move { write_handover(&folder, &relay, &name, &text).map_err(|error| error.to_string()) },
        move |result| Msg::HandoverWritten(to, request, read, handover, result),
    )
}

/// The handover file was written; only now switch the chat and send its pointer.
pub(super) fn handover_written(
    app: &mut App,
    to: SessionId,
    request: u64,
    read: LogRead,
    handover: Handover,
    result: Result<PathBuf, String>,
) -> Task<Msg> {
    if app.layout != Layout::Chat || !app.chat.switching || app.chat.switch_request != request {
        return Task::none();
    }
    let path = match result {
        Ok(path) => path,
        Err(error) => {
            app.chat.switching = false;
            app.chat.error = Some(format!("Could not save the handover transcript: {error}"));
            return Task::none();
        }
    };
    let text = pointer_prompt(&handover, &path);
    complete_switch(app, to, read, handover, text, Some(path))
}

fn complete_switch(
    app: &mut App,
    to: SessionId,
    read: LogRead,
    handover: Handover,
    text: String,
    path: Option<PathBuf>,
) -> Task<Msg> {
    let Some(index) = position(app, to) else {
        app.chat.switching = false;
        return Task::none();
    };
    let kind = app.panes[index].kind;
    let Some(bytes) = composer_bytes(&text) else {
        app.chat.switching = false;
        app.chat.error = Some("The handover transcript is empty.".into());
        return Task::none();
    };
    app.chat.switch(
        to,
        kind,
        read.handovers,
        divider_text(kind.label(), &handover),
    );
    super::pip_life::happened(
        app,
        crate::pip_life::PipEvent::Handover {
            name: "The chat".into(),
            to: kind.label().into(),
        },
    );
    app.chat.handover_file = path;
    app.focused = index;
    app.chat.error = None;
    app.chat.switching = false;
    app.send(Message::Input { session: to, bytes });
    Task::batch([
        submit_later(to, kind),
        read_active(app),
        commands_for_active(app),
    ])
}

/// Opens Explorer on the last handover transcript, when one was written.
pub(super) fn reveal_handover(app: &App) -> Task<Msg> {
    let Some(path) = app.chat.handover_file.clone() else {
        return Task::none();
    };
    Task::perform(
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
            let mut others: Vec<String> = Vec::new();
            for row in missed
                .iter()
                .filter(|row| row.kind == RowKind::Reply && row.who != kind.label())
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

/// Reads the active agent's log again while the chat is open and its last read is a second old.
pub(super) fn refresh(app: &mut App, now: Instant) -> Task<Msg> {
    let watches = super::chat_view::check_watches(app, now_millis());
    let dock = super::chat_dock::tick(app, now);
    if app.layout != Layout::Chat || !app.chat.refresh_due(now) {
        return Task::batch([watches, dock]);
    }
    Task::batch([watches, dock, read_active(app)])
}
