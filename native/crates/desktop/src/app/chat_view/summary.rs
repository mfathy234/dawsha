//! The session summary of the focused pane, read from its log: each prompt, the start of the answer, the files
//! changed and the commands run.

use super::{msg, ChatViewMsg, Msg};
use crate::app::App;
use dawsha_chat::Turn;
use iced::Task;

pub const PAGE: usize = 50;
const PROMPT_MAX: usize = 220;
const GIST_MAX: usize = 300;
const GIST_SENTENCES: usize = 3;
const COMMAND_MAX: usize = 160;

#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct SummaryTurn {
    pub prompt: String,
    pub gist: String,
    pub files: Vec<String>,
    pub commands: Vec<String>,
}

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
    Task::perform(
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

fn plain(text: &str) -> String {
    let flat = text.replace("**", "").replace("__", "").replace('`', "");
    flat.split_whitespace().collect::<Vec<_>>().join(" ")
}

/// Cuts at a word and marks the cut.
fn clip(text: &str, max: usize) -> String {
    let Some((end, _)) = text.char_indices().nth(max) else {
        return text.to_string();
    };
    let cut = &text[..end];
    let cut = match cut.rfind(' ') {
        Some(space) if space > max / 2 => &cut[..space],
        _ => cut,
    };
    format!("{}\u{2026}", cut.trim_end())
}

fn without_mark(line: &str) -> &str {
    let rest = line.trim_start_matches(['#', '>', '-', '*', '+']);
    let rest = rest.trim_start_matches(|c: char| c.is_ascii_digit());
    let rest = rest.strip_prefix(['.', ')']).unwrap_or(rest);
    match rest.strip_prefix(' ') {
        Some(words) if rest.len() < line.len() => words,
        _ => line,
    }
}

/// The first paragraph of a reply, cut to a few sentences.
pub fn gist(text: &str) -> String {
    let first = text
        .split("\n\n")
        .map(str::trim)
        .find(|part| !part.is_empty() && !part.starts_with("```"))
        .unwrap_or("");
    let line = plain(
        &first
            .lines()
            .map(without_mark)
            .collect::<Vec<_>>()
            .join(" "),
    );
    let mut ends = 0;
    let mut chars = line.char_indices().peekable();
    while let Some((at, c)) = chars.next() {
        let stops = matches!(c, '.' | '!' | '?' | '\u{3002}' | '\u{61f}');
        if stops && chars.peek().is_some_and(|(_, next)| *next == ' ') {
            ends += 1;
            if ends == GIST_SENTENCES {
                return clip(&line[..at + c.len_utf8()], GIST_MAX);
            }
        }
    }
    clip(&line, GIST_MAX)
}

/// One entry per prompt.
pub fn build(turns: &[Turn]) -> Vec<SummaryTurn> {
    let mut all = Vec::new();
    let mut draft = SummaryTurn::default();
    let mut reply = String::new();
    for turn in turns {
        if turn.role == "user" {
            seal(&mut all, &mut draft, &mut reply);
            draft.prompt = clip(&plain(&turn.text), PROMPT_MAX);
        } else if let Some(call) = &turn.tool {
            if call.verb == "Ran" {
                let command = clip(&plain(&call.target), COMMAND_MAX);
                draft
                    .commands
                    .extend(Some(command).filter(|c| !c.is_empty()));
            } else if let Some(path) = call
                .path
                .as_ref()
                .filter(|_| matches!(call.verb.as_str(), "Edited" | "Created") && !call.failed)
            {
                if !draft.files.contains(path) {
                    draft.files.push(path.clone());
                }
            }
        } else if turn.role == "assistant" && !turn.text.trim().is_empty() {
            reply.clone_from(&turn.text);
        }
    }
    seal(&mut all, &mut draft, &mut reply);
    all
}

fn seal(all: &mut Vec<SummaryTurn>, draft: &mut SummaryTurn, reply: &mut String) {
    let mut done = std::mem::take(draft);
    done.gist = gist(&std::mem::take(reply));
    if done != SummaryTurn::default() {
        all.push(done);
    }
}
