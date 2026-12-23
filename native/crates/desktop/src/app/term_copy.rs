//! "Copy last reply", "Copy typed prompt" and the jumps between prompts. What is copied comes from the agent's
//! log or the screen.

use super::term_tools::{ask, TermMsg};
use super::{position, App, Msg};
use crate::term_blocks::{self, Block, BlockKind};
use crate::term_state::Want;
use dawsha_core::ids::SessionId;
use iced::Task;

/// The start of the prompt (or shell command) above or below `top`.
pub(super) fn prompt_row(blocks: &[Block], top: usize, direction: i8) -> Option<usize> {
    let mut starts = blocks
        .iter()
        .filter(|b| matches!(b.kind, BlockKind::Prompt | BlockKind::Command))
        .map(|b| b.start);
    if direction < 0 {
        starts.filter(|row| *row < top).last()
    } else {
        starts.find(|row| *row > top)
    }
}

fn copy(app: &mut App, text: String) -> Task<Msg> {
    let lines = text.lines().count();
    let plural = if lines == 1 { "" } else { "s" };
    app.status = format!("Copied {lines} line{plural}");
    super::clips::copied(app, text)
}

pub(super) fn reply(app: &mut App) -> Task<Msg> {
    let Some(pane) = app.panes.get(app.focused) else {
        return Task::none();
    };
    let session = pane.snapshot.session;
    let Some(request) = super::session::request_for(pane) else {
        ask(app, session, Want::CopyReply);
        return Task::none();
    };
    let homes = app.locations.sessions.clone();
    Task::perform(
        async move {
            let log = crate::chat_log::read_log(homes.as_ref(), Some(request), None).ok()?;
            let mut said: Vec<&str> = log
                .turns
                .iter()
                .rev()
                .take_while(|turn| turn.role != "user")
                .filter(|turn| turn.role == "assistant" && !turn.text.trim().is_empty())
                .map(|turn| turn.text.trim())
                .collect();
            said.reverse();
            (!said.is_empty()).then(|| said.join("\n\n"))
        },
        move |text| Msg::Term(TermMsg::ReplyRead(session, text)),
    )
}

pub(super) fn reply_read(app: &mut App, session: SessionId, text: Option<String>) -> Task<Msg> {
    match text {
        Some(text) => copy(app, text),
        None => {
            ask(app, session, Want::CopyReply);
            Task::none()
        }
    }
}

/// What the screen printed after the last prompt.
pub(super) fn screen_reply(app: &mut App, session: SessionId) -> Task<Msg> {
    let kind = position(app, session).map(|i| app.panes[i].kind);
    let (Some(kind), Some(cache)) = (kind, app.term.cache.get(&session)) else {
        return Task::none();
    };
    let prompt = cache
        .blocks
        .iter()
        .rev()
        .find(|b| matches!(b.kind, BlockKind::Prompt | BlockKind::Command));
    let from = prompt.map_or(cache.screen_top, |block| block.start + 1);
    let text = term_blocks::lines(&cache.rows, from, cache.rows.len(), kind)
        .into_iter()
        .map(|line| line.text)
        .collect::<Vec<_>>()
        .join("\n");
    let text = text.trim().to_owned();
    if text.is_empty() {
        app.status = "Nothing to copy yet.".into();
        return Task::none();
    }
    copy(app, text)
}

pub(super) fn prompt(app: &mut App) -> Task<Msg> {
    let Some(pane) = app.panes.get(app.focused) else {
        return Task::none();
    };
    let lines: Vec<String> = pane
        .snapshot
        .lines
        .iter()
        .map(|line| pane.display_line(line))
        .collect();
    match crate::prompt_box::extract(&lines, usize::from(pane.snapshot.cols)) {
        Some(text) => {
            let count = text.chars().count();
            let plural = if count == 1 { "" } else { "s" };
            app.status = format!("Copied the prompt ({count} character{plural})");
            super::clips::copied(app, text)
        }
        None => {
            app.status = "Nothing typed yet".into();
            Task::none()
        }
    }
}
