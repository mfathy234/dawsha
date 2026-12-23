//! The pane menu's Export transcript and Continue in another agent, read from the agent's own log.

use super::pane_menu::PaneMenuMsg;
use super::{App, Msg, LAUNCHERS};
use crate::pane::Kind;
use dawsha_core::ids::SessionId;
use dawsha_core::message::HistoryRow;
use dawsha_recap::transcript::{Entry, ParsedSession, TranscriptDoc};
use dawsha_recap::transcript_export::{build_transcript_doc, DocRequest, LoadedSession};
use dawsha_sessions::SessionHomes;
use dawsha_timeline::log_tail::{LogAgent, LogRequest};
use iced::Task;
use std::path::{Path, PathBuf};

const HANDOFF_OUTPUT_LINES: usize = 40;

/// Where a transcript comes from, taken from the pane before the work leaves the window's thread.
pub(super) struct Source {
    homes: Option<SessionHomes>,
    request: Option<LogRequest>,
    agent: &'static str,
    project: String,
    folder: String,
    title: String,
    scrollback: String,
}

fn source(app: &App, session: SessionId, rows: &[HistoryRow]) -> Option<Source> {
    let pane = app.panes.iter().find(|p| p.snapshot.session == session)?;
    let folder = pane
        .launch
        .as_ref()
        .map(|launch| launch.cwd.clone())
        .or_else(|| pane.folder.clone())
        .unwrap_or_default();
    let project = Path::new(&folder).file_name().map_or_else(
        || "project".to_string(),
        |n| n.to_string_lossy().into_owned(),
    );
    Some(Source {
        homes: app.locations.sessions.clone(),
        request: super::session::request_for(pane),
        agent: pane.kind.label(),
        project,
        folder,
        title: pane.mine.name.clone().unwrap_or_default(),
        scrollback: crate::pane_text::reply(rows, None),
    })
}

/// The conversation saved in the agent's own log.
fn session_file(source: &Source) -> Option<LoadedSession> {
    let request = source.request.as_ref()?;
    let parse: fn(&str) -> ParsedSession = match request.agent {
        LogAgent::Claude => dawsha_recap::transcript_parse::parse_claude_session,
        LogAgent::Codex => dawsha_recap::transcript_parse::parse_codex_session,
        LogAgent::Agy => return None,
    };
    let mut locate = dawsha_sessions::timeline::log_locator(source.homes.clone()?);
    let path = locate(request)?;
    if std::fs::metadata(&path).ok()?.len() > crate::chat::TRANSCRIPT_MAX_BYTES as u64 {
        return None;
    }
    let raw = std::fs::read_to_string(&path).ok()?;
    Some(LoadedSession {
        session_id: request.session_id.clone()?,
        parsed: parse(&raw),
        modified_at: None,
    })
}

fn document(source: &Source) -> Option<TranscriptDoc> {
    let loaded = session_file(source).filter(|loaded| {
        loaded
            .parsed
            .entries
            .iter()
            .any(|entry| !matches!(entry, Entry::Tool { .. }))
    });
    let request = DocRequest {
        agent_label: source.agent,
        project_name: &source.project,
        folder: &source.folder,
        title: (!source.title.is_empty()).then_some(source.title.as_str()),
        scrollback: (!source.scrollback.is_empty()).then_some(source.scrollback.as_str()),
        changes: None,
    };
    build_transcript_doc(&request, loaded.as_ref())
}

pub(super) fn export(app: &mut App, session: SessionId, rows: &[HistoryRow]) -> Task<Msg> {
    let Some(source) = source(app, session, rows) else {
        return Task::none();
    };
    Task::perform(
        async move {
            let Some(doc) = document(&source) else {
                return Err("There is nothing to export yet.".to_owned());
            };
            let name = dawsha_recap::transcript_name::transcript_file_name(
                &source.project,
                Some(doc.title.as_str()),
                source.agent,
                chrono::Local::now(),
                dawsha_recap::transcript::Format::Markdown,
            );
            let picked = rfd::AsyncFileDialog::new()
                .set_title("Export transcript")
                .set_file_name(name)
                .add_filter("Markdown", &["md"])
                .add_filter("HTML", &["html"])
                .save_file()
                .await;
            let Some(picked) = picked else {
                return Ok(None);
            };
            let target = picked.path().to_path_buf();
            if !dawsha_core::local_path::is_local(&target) {
                return Err("Network and device paths are not used.".to_owned());
            }
            let format =
                dawsha_recap::transcript_name::format_from_path(&target.display().to_string());
            let text = dawsha_recap::transcript_render::render_transcript(&doc, format);
            crate::timeline_tools::write_export(&target, &text)?;
            Ok(Some(target.display().to_string()))
        },
        |done| Msg::PaneMenu(PaneMenuMsg::Exported(done)),
    )
}

/// The first message of the agent that takes the session over, as the released app writes it.
fn handoff_text(source: &Source, transcript: Option<&Path>) -> String {
    let title = if source.title.is_empty() {
        "(not captured, describe it here)"
    } else {
        &source.title
    };
    let mut text = format!(
        "Continue this task. Handoff from {} in {}.\n\nGoal: {title}",
        source.agent, source.project
    );
    if let Some(path) = transcript {
        text.push_str(&format!(
            "\nThe earlier conversation is saved at \"{}\". Read it first.",
            path.display()
        ));
    }
    let lines: Vec<&str> = source.scrollback.lines().collect();
    let tail = &lines[lines.len().saturating_sub(HANDOFF_OUTPUT_LINES)..];
    if !tail.is_empty() {
        text.push_str(&format!(
            "\n\nRecent terminal output (last {HANDOFF_OUTPUT_LINES} lines at most):\n{}",
            tail.join("\n")
        ));
    }
    text
}

fn save_transcript(source: &Source) -> Option<PathBuf> {
    session_file(source)?;
    let doc = document(source)?;
    let dir = dawsha_supervisor::paths::data_dir().join("handoffs");
    let name = dawsha_recap::transcript_name::transcript_file_name(
        &source.project,
        Some(doc.title.as_str()),
        source.agent,
        chrono::Local::now(),
        dawsha_recap::transcript::Format::Markdown,
    );
    let path = dir.join(name);
    std::fs::create_dir_all(&dir).ok()?;
    std::fs::write(
        &path,
        dawsha_recap::transcript_render::render_markdown(&doc),
    )
    .ok()?;
    Some(path)
}

pub(super) fn handoff(
    app: &mut App,
    session: SessionId,
    launcher: usize,
    rows: &[HistoryRow],
) -> Task<Msg> {
    let Some(source) = source(app, session, rows) else {
        return Task::none();
    };
    if source.folder.is_empty() || !dawsha_core::local_path::is_local(Path::new(&source.folder)) {
        app.status = "A new session cannot start in this folder.".into();
        return Task::none();
    }
    Task::perform(
        async move {
            let saved = save_transcript(&source);
            (handoff_text(&source, saved.as_deref()), source.folder)
        },
        move |(text, folder)| Msg::PaneMenu(PaneMenuMsg::HandoffReady(launcher, folder, text)),
    )
}

/// Opens the dialog with the message, to be read before the new session starts.
pub(super) fn handoff_ready(
    app: &mut App,
    launcher: usize,
    folder: String,
    text: String,
) -> Task<Msg> {
    if LAUNCHERS
        .get(launcher)
        .is_none_or(|(kind, _, _)| *kind == Kind::Shell)
    {
        return Task::none();
    }
    app.panel.session.ui.next = Some(super::in_chat::Continue {
        message: iced::widget::text_editor::Content::with_text(&text),
        launcher,
        folder,
        error: None,
    });
    iced::widget::operation::focus(super::in_chat::CONTINUE_ID)
}
