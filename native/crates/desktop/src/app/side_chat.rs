//! State and messages for a read-only copy beside a session.

use super::{App, Msg};
use crate::side_chat::CopyMarker;
use dawsha_core::ids::SessionId;
use iced::Task;
use std::collections::HashMap;
use std::sync::{atomic::AtomicBool, Arc};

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

#[derive(Default)]
pub struct SideChats {
    pub open: HashMap<SessionId, Side>,
    pub markers: Vec<CopyMarker>,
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
    Answered(SessionId, u64, Result<String, String>),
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
            }
        }
        SideChatMsg::Close(session) => {
            if let Some(side) = app.side_chats.open.remove(&session) {
                side.cancel
                    .store(true, std::sync::atomic::Ordering::Relaxed);
            }
        }
        SideChatMsg::Edit(session, action) => {
            if let Some(side) = app.side_chats.open.get_mut(&session) {
                side.draft.perform(action);
            }
        }
        SideChatMsg::Send(_)
        | SideChatMsg::Retry(_, _)
        | SideChatMsg::Add(_, _)
        | SideChatMsg::Copy(_, _)
        | SideChatMsg::Drag(_, _)
        | SideChatMsg::DragEnd(_) => {}
        SideChatMsg::Stop(session) => {
            if let Some(side) = app.side_chats.open.get(&session) {
                side.cancel
                    .store(true, std::sync::atomic::Ordering::Relaxed);
            }
        }
        SideChatMsg::Answered(session, asked, result) => {
            if let Some(side) = app
                .side_chats
                .open
                .get_mut(&session)
                .filter(|side| side.asked == asked)
            {
                if let Some(turn) = side.turns.last_mut() {
                    turn.answer = Some(result);
                }
            }
        }
    }
    Task::none()
}
