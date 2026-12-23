//! The session summary of the focused pane, read from its log: each prompt, the start of the answer, the files
//! changed and the commands run.

use super::{msg, ChatViewMsg, Msg};
use crate::app::App;
use crate::session_summary::build;
pub use crate::session_summary::SummaryTurn;
use iced::Task;

pub const PAGE: usize = 50;

#[derive(Debug, Clone)]
pub enum Body {
    Reading,
    /// Why there is nothing to show.
    Note(&'static str),
    Turns(Vec<SummaryTurn>),
}

#[derive(Debug, Clone)]
pub struct Summary {
    pub title: String,
    pub body: Body,
    pub shown: usize,
    request: u64,
}

pub(super) fn open(app: &mut App) -> Task<Msg> {
    let Some(pane) = app.panes.get(app.focused) else {
        return Task::none();
    };
    let title = pane.name.clone();
    let request = app.chat.view.summary.as_ref().map_or(0, |s| s.request) + 1;
    let log = crate::app::session::request_for(pane);
    let body = if log.is_some() {
        Body::Reading
    } else {
        Body::Note("This session has no log yet. Send a message and the summary will fill in.")
    };
    app.chat.view.summary = Some(Summary {
        title,
        body,
        shown: PAGE,
        request,
    });
    let Some(log) = log else {
        return Task::none();
    };
    let homes = app.locations.sessions.clone();
    crate::work::perform(
        async move {
            crate::chat_log::read_log(homes.as_ref(), Some(log), None)
                .map(|read| build(&read.turns))
        },
        move |result| msg(ChatViewMsg::SummaryRead(request, result)),
    )
}

pub(super) fn read(app: &mut App, request: u64, result: Result<Vec<SummaryTurn>, String>) {
    let Some(summary) = app
        .chat
        .view
        .summary
        .as_mut()
        .filter(|summary| summary.request == request)
    else {
        return;
    };
    summary.body = match result {
        Ok(turns) if turns.is_empty() => Body::Note("Nothing to summarise yet."),
        Ok(turns) => Body::Turns(turns),
        Err(_) => Body::Note("Could not read this session."),
    };
}
