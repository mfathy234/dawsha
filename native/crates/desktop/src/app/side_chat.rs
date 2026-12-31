//! State and messages for a read-only copy beside a session.

use super::{App, Msg};
use crate::side_chat::CopyMarker;
use dawsha_core::ids::SessionId;
use iced::Task;
use std::collections::HashMap;
use std::sync::{atomic::AtomicBool, Arc};
use std::time::Duration;

#[derive(Debug, Clone)]
pub struct SideTurn {
    pub question: String,
    pub answer: Option<Result<String, String>>,
    pub cost: Option<f64>,
}

pub struct Side {
    pub copy: Option<String>,
    pub turns: Vec<SideTurn>,
    pub draft: iced::widget::text_editor::Content,
    pub cancel: Arc<AtomicBool>,
    pub asked: u64,
    pub width: f32,
}

impl Side {
    fn new() -> Self {
        Self {
            copy: None,
            turns: Vec::new(),
            draft: iced::widget::text_editor::Content::new(),
            cancel: Arc::new(AtomicBool::new(false)),
            asked: 0,
            width: 380.0,
        }
    }
}

pub struct SideChats {
    pub open: HashMap<SessionId, Side>,
    pub markers: Vec<CopyMarker>,
}

impl Default for SideChats {
    fn default() -> Self {
        let markers = match crate::side_chat::load_markers(&crate::side_chat::marker_path()) {
            Ok(markers) => markers,
            Err(error) => {
                tracing::warn!(%error, "could not load side chat copy markers");
                Vec::new()
            }
        };
        Self {
            open: HashMap::new(),
            markers,
        }
    }
}

#[derive(Debug, Clone)]
pub enum SideChatMsg {
    Open(SessionId, String),
    Close(SessionId),
    Edit(SessionId, iced::widget::text_editor::Action),
    Send(SessionId),
    Retry(SessionId, usize),
    Stop(SessionId),
    Add(SessionId, usize),
    Copy(SessionId, usize),
    Drag(SessionId, f32),
    DragEnd(SessionId),
    Answered(SessionId, u64, Result<String, String>, Option<String>),
}

pub fn is_copy(session_id: &str, markers: &[CopyMarker]) -> bool {
    crate::side_chat::is_copy(session_id, markers)
}

pub(super) fn update(app: &mut App, message: SideChatMsg) -> Task<Msg> {
    match message {
        SideChatMsg::Open(session, _) => {
            if app
                .panes
                .iter()
                .any(|pane| pane.snapshot.session == session)
            {
                app.side_chats.open.entry(session).or_insert_with(Side::new);
                super::panes::resize_all(app);
            }
        }
        SideChatMsg::Close(session) => {
            if let Some(side) = app.side_chats.open.remove(&session) {
                side.cancel
                    .store(true, std::sync::atomic::Ordering::Relaxed);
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
        SideChatMsg::Drag(_, _) | SideChatMsg::DragEnd(_) => {}
        SideChatMsg::Stop(session) => {
            if let Some(side) = app.side_chats.open.get(&session) {
                side.cancel
                    .store(true, std::sync::atomic::Ordering::Relaxed);
            }
        }
        SideChatMsg::Answered(session, asked, result, copy) => {
            if let Some(side) = app
                .side_chats
                .open
                .get_mut(&session)
                .filter(|side| side.asked == asked)
            {
                if let Some(turn) = side.turns.last_mut() {
                    turn.answer = Some(result);
                }
                if copy.is_some() {
                    side.copy = copy;
                }
            }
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
        .cloned()
}

fn copy_answer(app: &App, session: SessionId, index: usize) -> Task<Msg> {
    answer_at(app, session, index).map_or_else(Task::none, iced::clipboard::write)
}

fn add_answer(app: &mut App, session: SessionId, index: usize) {
    let Some(answer) = answer_at(app, session, index) else {
        return;
    };
    if app.chat.active_session() == Some(session) {
        let existing = app.chat.draft.trim();
        let text = if existing.is_empty() {
            answer
        } else {
            format!("{existing}\n\n{answer}")
        };
        app.chat.set_draft(&text);
    } else if let Some(pane_index) = app
        .panes
        .iter()
        .position(|pane| pane.snapshot.session == session)
    {
        if let Err(reason) = super::pr_watch::insert_into_pane(app, pane_index, &answer) {
            app.status = reason;
        }
    }
}

fn ask(app: &mut App, session: SessionId, retry: Option<usize>) -> Task<Msg> {
    let Some(pane) = app
        .panes
        .iter()
        .find(|pane| pane.snapshot.session == session)
    else {
        return Task::none();
    };
    let Some(side) = app.side_chats.open.get_mut(&session) else {
        return Task::none();
    };
    if side.turns.iter().any(|turn| turn.answer.is_none()) {
        return Task::none();
    }
    let question = match retry {
        Some(index) => side.turns.get(index).map(|turn| turn.question.clone()),
        None => Some(side.draft.text().trim().to_string()),
    };
    let Some(question) = question.filter(|text| !text.is_empty()) else {
        return Task::none();
    };
    if retry.is_none() {
        side.turns.push(SideTurn {
            question: question.clone(),
            answer: None,
            cost: None,
        });
        side.draft = iced::widget::text_editor::Content::new();
    } else if let Some(turn) = side.turns.get_mut(retry.unwrap_or_default()) {
        turn.answer = None;
    }
    side.asked = side.asked.wrapping_add(1);
    side.cancel = Arc::new(AtomicBool::new(false));
    let asked = side.asked;
    let cancel = Arc::clone(&side.cancel);
    let copy_id = side.copy.clone();
    let request = crate::side_chat::SideChatRequest {
        kind: pane.kind,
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
            .map(|choice| choice.model.id.clone()),
    };
    let index = super::LAUNCHERS
        .iter()
        .find(|(kind, _, _)| *kind == pane.kind)
        .map(|(_, env, _)| *env);
    let configured = index.and_then(|name| std::env::var(name).ok());
    let question = if copy_id.is_none() {
        format!("Answer this side question about the work so far. Only read files. Change nothing and run nothing.\n\n{question}")
    } else {
        question
    };
    let marker_file = crate::side_chat::marker_path();
    let search = crate::agent_program::this_pc();
    let folder = request.folder.clone();
    let kind = request.kind;
    let source_id = request.session_id.clone();
    crate::work::perform(
        async move {
            let command = if let Some(copy_id) = copy_id
                .as_deref()
                .filter(|_| kind == crate::pane::Kind::Claude)
            {
                let args = crate::agent_once::claude_again(copy_id, request.model.as_deref())?;
                let found =
                    crate::agent_program::find(kind, configured.as_deref(), &args, &search)?;
                crate::side_chat::SideChatCommand {
                    program: found.program,
                    args: found.before.into_iter().chain(args).collect(),
                    folder: folder.clone(),
                    model: request.model.clone(),
                    marker: None,
                }
            } else if let Some(copy_id) = copy_id
                .as_deref()
                .filter(|_| kind == crate::pane::Kind::Codex)
            {
                let home =
                    std::path::PathBuf::from(std::env::var_os("USERPROFILE").unwrap_or_default());
                let checked = crate::side_chat::check_codex_mcp_for(
                    configured.as_deref(),
                    search.clone(),
                    home,
                    &folder,
                )
                .await?;
                let args = crate::agent_once::codex_args(
                    None,
                    Some(copy_id),
                    request.model.as_deref(),
                    &checked,
                )?;
                let found =
                    crate::agent_program::find(kind, configured.as_deref(), &args, &search)?;
                crate::side_chat::SideChatCommand {
                    program: found.program,
                    args: found.before.into_iter().chain(args).collect(),
                    folder: folder.clone(),
                    model: request.model.clone(),
                    marker: None,
                }
            } else {
                crate::side_chat::checked_command_at(
                    &request,
                    configured.as_deref(),
                    search.clone(),
                    std::path::PathBuf::from(std::env::var_os("USERPROFILE").unwrap_or_default()),
                    &marker_file,
                )
                .await?
            };
            let output = crate::agent_once::run_process(crate::agent_once::Run {
                program: &command.program,
                args: &command.args,
                folder: std::path::Path::new(&folder),
                claude_home: None,
                input: Some(question.into_bytes()),
                limit: Duration::from_secs(300),
                cancel: Some(&cancel),
                most: (2_000_000, 200_000),
            })?;
            if !output.status.success() {
                return Err("The side question did not finish.".into());
            }
            let text = String::from_utf8(output.stdout)
                .map_err(|_| "The answer could not be read.".to_string())?;
            let answer = if kind == crate::pane::Kind::Claude {
                crate::agent_once::read_claude_answer(&text)
            } else {
                crate::agent_once::read_codex_answer(&text)
            }?;
            if kind == crate::pane::Kind::Codex {
                if let (Some(source_session_id), Some(copy_session_id)) =
                    (source_id, answer.session_id.as_ref())
                {
                    let mut markers = crate::side_chat::load_markers(&marker_file)?;
                    markers.push(CopyMarker {
                        source_session_id,
                        copy_session_id: copy_session_id.clone(),
                    });
                    crate::side_chat::save_markers(&marker_file, &markers)?;
                }
            }
            let marker = command
                .marker
                .or_else(|| {
                    (kind == crate::pane::Kind::Codex).then(|| CopyMarker {
                        source_session_id: source_id.clone().unwrap_or_default(),
                        copy_session_id: answer.session_id.clone().unwrap_or_default(),
                    })
                })
                .filter(|marker| !marker.copy_session_id.is_empty());
            Ok((answer, marker))
        },
        move |result| {
            let (result, copy) = match result {
                Ok((answer, marker)) => {
                    (Ok(answer.text), marker.map(|marker| marker.copy_session_id))
                }
                Err(error) => (Err(error), None),
            };
            Msg::SideChat(SideChatMsg::Answered(session, asked, result, copy))
        },
    )
}
