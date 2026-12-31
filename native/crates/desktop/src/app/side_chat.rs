//! State and messages for a read-only copy beside a session.

use super::{App, Msg};
use crate::agent_once::{Answer, Question};
use crate::pane::Kind;
use crate::side_chat::{CopyMarker, SideChatRequest};
use crate::worktree_setup::Account;
use dawsha_core::ids::SessionId;
use iced::Task;
use std::collections::HashMap;
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::Arc;
use std::time::Duration;

/// A pane narrower than this shows either the conversation or the side chat, not both.
pub const NARROW: f32 = 760.0;
const FIRST_WIDTH: f32 = 380.0;
const LEAST_WIDTH: f32 = 300.0;
/// The gap between the conversation and the side chat, where the width is changed.
pub const GAP: f32 = crate::ui::tokens::SP2;
/// The longest one answer may take.
const LIMIT: Duration = Duration::from_secs(300);
/// Said to the agent before the person's first question.
const FIRST: &str = "Answer this side question about the work so far. Only read files. Change nothing and run nothing.";

/// An answer and its text as blocks, read once.
#[derive(Debug, Clone)]
pub struct SideAnswer {
    pub text: String,
    pub blocks: Vec<dawsha_chat::markdown::Block>,
}

#[derive(Debug, Clone)]
pub struct SideTurn {
    pub question: String,
    /// None while the agent works on it.
    pub answer: Option<Result<SideAnswer, String>>,
}

/// One session's side chat, while it is open.
pub struct Side {
    /// The copied conversation, once the first answer came.
    copy: Option<String>,
    pub turns: Vec<SideTurn>,
    pub draft: iced::widget::text_editor::Content,
    cancel: Arc<AtomicBool>,
    asked: u64,
}

impl Side {
    fn new() -> Self {
        Self {
            copy: None,
            turns: Vec::new(),
            draft: iced::widget::text_editor::Content::new(),
            cancel: Arc::new(AtomicBool::new(false)),
            asked: 0,
        }
    }

    pub fn waiting(&self) -> bool {
        self.turns.iter().any(|turn| turn.answer.is_none())
    }

    fn stop(&self) {
        self.cancel.store(true, Ordering::Relaxed);
    }

    /// Puts an answer under the question that waits for it; an answer to an older question is dropped.
    fn answered(&mut self, asked: u64, result: Result<Answer, String>) {
        if self.asked != asked {
            return;
        }
        let result = result.map(|answer| {
            if answer.session_id.is_some() {
                self.copy.clone_from(&answer.session_id);
            }
            SideAnswer {
                blocks: dawsha_chat::markdown::parse(&answer.text),
                text: answer.text,
            }
        });
        if let Some(turn) = self.turns.iter_mut().find(|turn| turn.answer.is_none()) {
            turn.answer = Some(result);
        }
    }
}

/// Closing the side chat or its session ends the question that is still running.
impl Drop for Side {
    fn drop(&mut self) {
        self.stop();
    }
}

pub struct SideChats {
    pub open: HashMap<SessionId, Side>,
    pub markers: Vec<CopyMarker>,
    width: f32,
    held: Option<f32>,
}

impl Default for SideChats {
    fn default() -> Self {
        // A list that cannot be read only means that older copies are told apart by their own records.
        let markers =
            crate::side_chat::load_markers(&crate::side_chat::marker_path()).unwrap_or_default();
        Self {
            open: HashMap::new(),
            markers,
            width: FIRST_WIDTH,
            held: None,
        }
    }
}

impl SideChats {
    /// The width the side chat of `session` takes from a pane this wide; None when it is closed or fills the pane.
    pub fn beside(&self, session: SessionId, pane: f32) -> Option<f32> {
        (self.open.contains_key(&session) && pane >= NARROW)
            .then(|| self.width.clamp(LEAST_WIDTH, pane / 2.0))
    }

    /// Whether the side chat of `session` fills a pane this wide.
    pub fn fills(&self, session: SessionId, pane: f32) -> bool {
        self.open.contains_key(&session) && pane < NARROW
    }
}

#[derive(Debug, Clone)]
pub enum SideChatMsg {
    Open(SessionId),
    Close(SessionId),
    Edit(SessionId, iced::widget::text_editor::Action),
    Send(SessionId),
    Retry(SessionId, usize),
    Stop(SessionId),
    Add(SessionId, usize),
    Copy(SessionId, usize),
    DragStart,
    Drag(f32),
    DragEnd,
    DragReset,
    Answered(SessionId, u64, Result<Answer, String>),
}

pub fn composer_id(session: SessionId) -> iced::widget::Id {
    iced::widget::Id::from(format!("side-chat-{}", session.0))
}

pub fn thread_id(session: SessionId) -> iced::widget::Id {
    iced::widget::Id::from(format!("side-chat-thread-{}", session.0))
}

pub fn is_copy(session_id: &str, markers: &[CopyMarker]) -> bool {
    crate::side_chat::is_copy(session_id, markers)
}

pub(super) fn update(app: &mut App, message: SideChatMsg) -> Task<Msg> {
    match message {
        SideChatMsg::Open(session) => {
            if app
                .panes
                .iter()
                .any(|pane| pane.snapshot.session == session)
            {
                app.side_chats.open.entry(session).or_insert_with(Side::new);
                super::panes::resize_all(app);
                return iced::widget::operation::focus(composer_id(session));
            }
        }
        SideChatMsg::Close(session) => {
            if app.side_chats.open.remove(&session).is_some() {
                super::panes::resize_all(app);
            }
        }
        SideChatMsg::Edit(session, action) => {
            if let Some(side) = app.side_chats.open.get_mut(&session) {
                side.draft.perform(action);
            }
        }
        SideChatMsg::Send(session) => return ask(app, session, None),
        SideChatMsg::Retry(session, turn) => return ask(app, session, Some(turn)),
        SideChatMsg::Add(session, index) => add_answer(app, session, index),
        SideChatMsg::Copy(session, index) => return copy_answer(app, session, index),
        SideChatMsg::DragStart => {
            app.side_chats.held = Some(app.side_chats.width);
        }
        SideChatMsg::Drag(moved) => {
            if let Some(from) = app.side_chats.held {
                app.side_chats.width = (from - moved).max(LEAST_WIDTH);
            }
        }
        SideChatMsg::DragEnd => {
            app.side_chats.held = None;
            super::panes::resize_all(app);
        }
        SideChatMsg::DragReset => {
            app.side_chats.held = None;
            app.side_chats.width = FIRST_WIDTH;
            super::panes::resize_all(app);
        }
        SideChatMsg::Stop(session) => {
            if let Some(side) = app.side_chats.open.get(&session) {
                side.stop();
            }
        }
        SideChatMsg::Answered(session, asked, result) => {
            // The resume list leaves the copy out from now on, not only after a restart.
            if let Ok(markers) = crate::side_chat::load_markers(&crate::side_chat::marker_path()) {
                app.side_chats.markers = markers;
            }
            let Some(side) = app.side_chats.open.get_mut(&session) else {
                return Task::none();
            };
            side.answered(asked, result);
            return iced::widget::operation::snap_to_end(thread_id(session));
        }
    }
    Task::none()
}

fn answer_at(app: &App, session: SessionId, index: usize) -> Option<String> {
    app.side_chats
        .open
        .get(&session)?
        .turns
        .get(index)?
        .answer
        .as_ref()?
        .as_ref()
        .ok()
        .map(|answer| answer.text.clone())
}

fn copy_answer(app: &App, session: SessionId, index: usize) -> Task<Msg> {
    answer_at(app, session, index).map_or_else(Task::none, iced::clipboard::write)
}

/// Puts an answer after what stands in the session's message box, or in the terminal's input. It is never sent.
fn add_answer(app: &mut App, session: SessionId, index: usize) {
    let Some(answer) = answer_at(app, session, index) else {
        return;
    };
    let answer = crate::side_chat::add_to_session_text(&answer);
    if app.chat.active_session() == Some(session) && app.chat.shown(session) {
        let text = joined(&app.chat.draft, &answer);
        app.chat.set_draft(&text);
        return;
    }
    let pane = app
        .panes
        .iter()
        .position(|pane| pane.snapshot.session == session);
    if let Some(Err(reason)) = pane.map(|at| super::pr_watch::insert_into_pane(app, at, &answer)) {
        app.status = reason;
    }
}

fn joined(draft: &str, answer: &str) -> String {
    match draft.trim_end() {
        "" => answer.to_string(),
        draft => format!("{draft}\n\n{answer}"),
    }
}

/// Everything one question needs, read from the session before the work leaves the window.
struct Asking {
    request: SideChatRequest,
    copy: Option<String>,
    question: String,
    configured: Option<String>,
    claude_home: Option<String>,
    cancel: Arc<AtomicBool>,
}

fn ask(app: &mut App, session: SessionId, retry: Option<usize>) -> Task<Msg> {
    let Some(at) = app
        .panes
        .iter()
        .position(|pane| pane.snapshot.session == session)
    else {
        return Task::none();
    };
    let Some(question) = put_question(app, session, retry) else {
        return Task::none();
    };
    let pane = &app.panes[at];
    let (kind, account) = (pane.kind, pane.account.clone());
    let request = SideChatRequest {
        kind,
        session_id: pane.agent_session.clone(),
        begun: pane.launch.is_some(),
        folder: pane
            .launch
            .as_ref()
            .map_or_else(String::new, |launch| launch.cwd.clone()),
        model: app
            .chat
            .running
            .get(&session)
            .map(|choice| choice.model.id.clone())
            .filter(|id| dawsha_models::valid_id(id)),
    };
    let claude_home = if kind == Kind::Claude {
        super::own_account::folder_for(app, &Account::Same(account), &[])
    } else {
        Ok(None)
    };
    let Some(side) = app.side_chats.open.get_mut(&session) else {
        return Task::none();
    };
    side.asked = side.asked.wrapping_add(1);
    side.cancel = Arc::new(AtomicBool::new(false));
    let asked = side.asked;
    let claude_home = match claude_home {
        Ok(home) => home,
        Err(why) => {
            side.answered(asked, Err(why));
            return Task::none();
        }
    };
    let asking = Asking {
        request,
        copy: side.copy.clone(),
        question,
        configured: super::LAUNCHERS
            .iter()
            .find(|(launcher, _, _)| *launcher == kind)
            .and_then(|(_, name, _)| std::env::var(name).ok())
            .filter(|path| !path.is_empty()),
        claude_home,
        cancel: Arc::clone(&side.cancel),
    };
    Task::batch([
        iced::widget::operation::snap_to_end(thread_id(session)),
        crate::work::perform(answer(asking), move |result| {
            Msg::SideChat(SideChatMsg::Answered(session, asked, result))
        }),
    ])
}

/// Puts the draft, or the question that is asked again, at its place as waiting. None when one is on its way already.
fn put_question(app: &mut App, session: SessionId, retry: Option<usize>) -> Option<String> {
    let side = app.side_chats.open.get_mut(&session)?;
    if side.waiting() {
        return None;
    }
    if let Some(turn) = retry {
        let turn = side.turns.get_mut(turn)?;
        turn.answer = None;
        return Some(turn.question.clone());
    }
    let question = side.draft.text().trim().to_string();
    if question.is_empty() {
        return None;
    }
    side.turns.push(SideTurn {
        question: question.clone(),
        answer: None,
    });
    side.draft = iced::widget::text_editor::Content::new();
    Some(question)
}

async fn answer(asking: Asking) -> Result<Answer, String> {
    let marker_file = crate::side_chat::marker_path();
    let source = asking.request.session_id.clone();
    let kind = asking.request.kind;
    let first = asking.copy.is_none();
    let (program, args) = command(&asking, &marker_file).await?;
    let question = Question {
        kind,
        program,
        args,
        folder: asking.request.folder,
        claude_home: asking.claude_home,
        prompt: if first {
            format!("{FIRST}\n\n{}", asking.question)
        } else {
            asking.question
        },
        limit: LIMIT,
    };
    let cancel = asking.cancel;
    let answer = tokio::task::spawn_blocking(move || crate::agent_once::ask(&question, &cancel))
        .await
        .map_err(|_| "The side question stopped unexpectedly.".to_string())??;
    // Codex names its copy only in the answer; Claude's name was kept before it started.
    if let (true, Kind::Codex, Some(source), Some(copy)) =
        (first, kind, source, answer.session_id.clone())
    {
        let mut markers = crate::side_chat::load_markers(&marker_file)?;
        markers.push(CopyMarker {
            source_session_id: source,
            copy_session_id: copy,
        });
        crate::side_chat::save_markers(&marker_file, &markers)?;
    }
    Ok(answer)
}

/// The program and its arguments: a new copy for the first question, the same copy for the next ones.
async fn command(
    asking: &Asking,
    marker_file: &std::path::Path,
) -> Result<(String, Vec<String>), String> {
    let request = &asking.request;
    let configured = asking.configured.as_deref();
    let search = crate::agent_program::this_pc();
    let home = std::path::PathBuf::from(std::env::var_os("USERPROFILE").unwrap_or_default());
    let model = request.model.as_deref();
    let Some(copy) = asking.copy.as_deref() else {
        let made =
            crate::side_chat::checked_command_at(request, configured, search, home, marker_file)
                .await?;
        return Ok((made.program, made.args));
    };
    let args = if request.kind == Kind::Claude {
        crate::agent_once::claude_again(copy, model)?
    } else {
        let checked = crate::side_chat::check_codex_mcp_for(
            configured,
            search.clone(),
            home,
            &request.folder,
        )
        .await?;
        crate::agent_once::codex_args(None, Some(copy), model, &checked)?
    };
    let found = crate::agent_program::find(request.kind, configured, &args, &search)?;
    Ok((
        found.program,
        found.before.into_iter().chain(args).collect(),
    ))
}

#[cfg(test)]
mod tests {
    use super::*;

    fn said(text: &str, copy: &str) -> Result<Answer, String> {
        Ok(Answer {
            text: text.into(),
            session_id: Some(copy.into()),
            cost: None,
        })
    }

    #[test]
    fn an_answer_to_an_older_question_is_dropped_and_the_copy_is_kept() {
        let mut side = Side::new();
        side.turns.push(SideTurn {
            question: "Why?".into(),
            answer: None,
        });
        side.asked = 2;
        side.answered(1, said("old", "a"));
        assert!(side.waiting() && side.copy.is_none());
        side.answered(2, said("new", "b"));
        assert!(!side.waiting());
        assert_eq!(side.copy.as_deref(), Some("b"));
    }

    #[test]
    fn closing_the_side_chat_ends_its_question() {
        let side = Side::new();
        let cancel = Arc::clone(&side.cancel);
        drop(side);
        assert!(cancel.load(Ordering::Relaxed));
    }

    #[test]
    fn an_added_answer_follows_what_was_being_written() {
        assert_eq!(joined("", "Answer"), "Answer");
        assert_eq!(joined("Do this.\n", "Answer"), "Do this.\n\nAnswer");
    }
}
