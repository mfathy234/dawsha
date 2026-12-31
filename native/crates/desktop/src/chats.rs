//! One chat for each pane. The one being drawn or handled is selected, and `app.chat` reads and writes it.

use crate::chat::ChatState;
use dawsha_core::ids::SessionId;
use std::cell::Cell;
use std::ops::{Deref, DerefMut};

/// The chats of the panes, keyed by the pane's session.
#[derive(Debug, Default)]
pub struct Chats {
    open: Vec<(SessionId, ChatState)>,
    /// What a pane without a chat reads: always empty.
    blank: ChatState,
    current: Cell<Option<usize>>,
    /// How many updates are running inside one another.
    pub depth: u8,
    /// The pane whose chat last had the keyboard.
    pub typing: Option<SessionId>,
    /// The layout and the panes on screen after the last update, while one of them shows its chat.
    pub(crate) stood: Option<(crate::app::Layout, Vec<(SessionId, bool)>)>,
    pub(crate) memory: crate::app::chat_memory::Memory,
}

impl Deref for Chats {
    type Target = ChatState;

    fn deref(&self) -> &ChatState {
        let found = self.current.get().and_then(|at| self.open.get(at));
        found.map_or(&self.blank, |(_, chat)| chat)
    }
}

impl DerefMut for Chats {
    fn deref_mut(&mut self) -> &mut ChatState {
        match self.current.get().and_then(|at| self.open.get_mut(at)) {
            Some((_, chat)) => chat,
            None => &mut self.blank,
        }
    }
}

impl Chats {
    fn place(&self, session: SessionId) -> Option<usize> {
        self.open.iter().position(|(held, _)| *held == session)
    }

    /// Makes `session`'s chat the one `app.chat` means; a session without one reads as empty.
    pub fn select(&self, session: Option<SessionId>) {
        self.current.set(session.and_then(|s| self.place(s)));
    }

    /// The session of the selected chat.
    pub fn selected(&self) -> Option<SessionId> {
        let found = self.current.get().and_then(|at| self.open.get(at));
        found.map(|(session, _)| *session)
    }

    pub fn of(&self, session: SessionId) -> Option<&ChatState> {
        self.place(session).map(|at| &self.open[at].1)
    }

    pub fn of_mut(&mut self, session: SessionId) -> Option<&mut ChatState> {
        self.place(session).map(|at| &mut self.open[at].1)
    }

    /// Whether the pane of `session` shows its chat rather than its terminal.
    pub fn shown(&self, session: SessionId) -> bool {
        self.of(session).is_some_and(|chat| chat.shown)
    }

    pub fn ensure(&mut self, session: SessionId) -> &mut ChatState {
        let at = match self.place(session) {
            Some(at) => at,
            None => {
                self.open.push((session, ChatState::default()));
                self.open.len() - 1
            }
        };
        &mut self.open[at].1
    }

    pub fn insert(&mut self, session: SessionId, chat: ChatState) {
        let selected = self.selected();
        *self.ensure(session) = chat;
        self.select(selected);
    }

    pub fn remove(&mut self, session: SessionId) -> Option<ChatState> {
        let selected = self.selected();
        let taken = self.place(session).map(|at| self.open.remove(at).1);
        self.select(selected);
        taken
    }

    /// The name of the model the chat that has `session` gave it.
    pub fn model_name_of(&self, session: SessionId) -> Option<String> {
        self.open
            .iter()
            .find_map(|(_, chat)| chat.model_name(session))
    }

    pub fn sessions(&self) -> Vec<SessionId> {
        self.open.iter().map(|(session, _)| *session).collect()
    }

    /// Takes over a chat that was started on the empty one.
    pub fn adopt(&mut self, shown: bool) {
        let Some(session) = self.blank.active_session() else {
            return;
        };
        let mut chat = std::mem::take(&mut self.blank);
        chat.shown |= shown;
        self.insert(session, chat);
    }
}
