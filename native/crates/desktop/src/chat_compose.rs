//! The state and rules of the chat's message box: completion, history, queued messages, menus and the docked cards.
//! Nothing here draws or touches the window.

mod ask;
mod ask_log;
mod background;
mod complete;
mod screen;

pub use ask::{
    ask_key, gate, plan, read_ask, shows, Ask, Gate, Need, Pick, Question, Step, RETRY_MS,
};
pub use ask_log::{pending_ask, LoggedAsk};
pub use background::{background_work, elapsed, summary, Work, WorkStatus};
pub use complete::{
    completion_token, list_files, ranked, walk_files, Complete, Listing, Row, RowAction, Token,
    TokenKind,
};
pub use screen::{
    detect_terminal_menu, last_rows, limit_of, permission_of, screen_tail, Limit, Permission,
    Screen, SCREEN_ROWS,
};

use crate::chat_log::PlanLine;
use dawsha_core::ids::SessionId;
use iced::widget::text_editor::{Action, Content, Cursor, Motion, Position};
use std::collections::{HashMap, HashSet};
use std::sync::Arc;
use std::time::Instant;

/// How tall the message box grows before it scrolls.
pub const EDITOR_MAX: f32 = 140.0;
/// How many sent messages the Up key walks through, per session.
pub const HISTORY_MAX: usize = 50;
/// From this share of the context window the note offers to compact.
pub const CONTEXT_NOTE_AT: u8 = 85;
/// The models Claude Code takes after `/model`, with the hint shown beside them.
pub const CLAUDE_MODELS: [(&str, &str, &str); 3] = [
    ("opus", "Opus", "default"),
    ("sonnet", "Sonnet", ""),
    ("haiku", "Haiku", ""),
];
/// The effort levels Claude Code takes after `/effort`.
pub const CLAUDE_EFFORTS: [&str; 5] = ["low", "medium", "high", "xhigh", "max"];

/// The menu open above or under the chat box.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum ChatMenu {
    Model,
    Context,
    Agents,
}

/// A message kept by Dawsha until the agent can take it.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Pending {
    pub id: u64,
    pub session: SessionId,
    pub text: String,
    /// Not sent before this time, in milliseconds since 1970 (a usage limit's reset).
    pub send_at: Option<i64>,
}

#[derive(Debug, Default)]
pub struct Compose {
    pub editor: Content,
    pub complete: Option<Complete>,
    /// The files offered after `@`, with the folder they were listed in.
    pub files: Option<(String, Arc<Listing>)>,
    pub files_loading: bool,
    /// Where the `@` word the files were last listed for starts.
    pub listed_at: Option<usize>,
    pub history: HashMap<SessionId, Vec<String>>,
    /// The history entry shown, and the draft it replaced.
    pub history_at: Option<(usize, String)>,
    pub pending: Vec<Pending>,
    /// Typed into the agent, not in its log yet.
    pub sent: Vec<crate::app::chat_sent::Sent>,
    pub next_pending: u64,
    pub menu: Option<ChatMenu>,
    pub effort: HashMap<SessionId, String>,
    /// The quiet lines for model and effort changes the log prints no row for.
    pub quiet: Vec<(SessionId, String)>,
    pub note_dismissed: bool,
    /// The clear confirmation is open for this session.
    pub clearing: Option<SessionId>,
    /// The agent whose handover is being previewed, with the text it would get.
    pub preview: Option<(SessionId, String)>,
    pub plan: Vec<PlanLine>,
    pub plan_open: bool,
    pub screen: Screen,
    pub checked_at: Option<Instant>,
    /// When a kept message was last typed into each session.
    pub released_at: HashMap<SessionId, Instant>,
    /// The logged question the active session still waits on.
    pub logged: Option<(SessionId, LoggedAsk)>,
    pub background: Vec<Work>,
    pub background_open: bool,
    pub background_shown: HashSet<String>,
    /// The agents whose command was not found.
    pub missing: Vec<crate::pane::Kind>,
    /// The attached picture shown large.
    pub viewing: Option<String>,
}

impl Compose {
    /// Puts `text` in the box, the cursor at its end.
    pub fn set_text(&mut self, text: &str) {
        self.editor = Content::with_text(text);
        self.editor.perform(Action::Move(Motion::DocumentEnd));
    }

    /// The cursor's place as a byte offset into [`Content::text`].
    pub fn caret(&self) -> usize {
        let Cursor { position, .. } = self.editor.cursor();
        let before: usize = self
            .editor
            .lines()
            .take(position.line)
            .map(|line| line.text.len() + 1)
            .sum();
        before + position.column
    }

    pub fn move_caret(&mut self, byte: usize) {
        let mut left = byte;
        let mut at = Position { line: 0, column: 0 };
        for (index, line) in self.editor.lines().enumerate() {
            at = Position {
                line: index,
                column: left.min(line.text.len()),
            };
            if left <= line.text.len() {
                break;
            }
            left -= line.text.len() + 1;
        }
        self.editor.move_to(Cursor {
            position: at,
            selection: None,
        });
    }

    pub fn on_first_line(&self) -> bool {
        self.editor.cursor().position.line == 0
    }

    pub fn on_last_line(&self) -> bool {
        self.editor.cursor().position.line + 1 >= self.editor.line_count()
    }

    pub fn remember(&mut self, session: SessionId, text: &str) {
        let list = self.history.entry(session).or_default();
        if !text.is_empty() && list.last().is_none_or(|last| last != text) {
            list.push(text.to_string());
        }
        let extra = list.len().saturating_sub(HISTORY_MAX);
        list.drain(..extra);
        self.history_at = None;
    }

    /// The text `direction` steps away in the history (-1 is older), or None when there is nothing further.
    pub fn recall(&mut self, session: SessionId, draft: &str, direction: i8) -> Option<String> {
        let list = self.history.get(&session)?;
        let (at, kept) = match &self.history_at {
            Some((at, kept)) => (Some(*at), kept.clone()),
            None => (None, draft.to_string()),
        };
        let next = match (at, direction < 0) {
            (None, true) => list.len().checked_sub(1)?,
            (None, false) => return None,
            (Some(at), true) => at.saturating_sub(1),
            (Some(at), false) if at + 1 < list.len() => at + 1,
            (Some(_), false) => {
                self.history_at = None;
                return Some(kept);
            }
        };
        let text = list.get(next)?.clone();
        self.history_at = Some((next, kept));
        Some(text)
    }

    pub fn queue(&mut self, session: SessionId, text: String, send_at: Option<i64>) {
        self.next_pending += 1;
        self.pending.push(Pending {
            id: self.next_pending,
            session,
            text,
            send_at,
        });
    }

    /// Puts a kept message back in the box, ahead of what is typed there, and gives the joined text.
    pub fn take_back(&mut self, id: u64, draft: &str) -> Option<String> {
        let at = self.pending.iter().position(|item| item.id == id)?;
        let held = self.pending.remove(at).text;
        Some(if draft.trim().is_empty() {
            held
        } else {
            format!("{held}\n\n{draft}")
        })
    }

    /// The first kept message that is due for `session`.
    pub fn due(&self, session: SessionId, now_ms: i64) -> Option<u64> {
        self.pending
            .iter()
            .find(|item| item.session == session && item.send_at.is_none_or(|at| at <= now_ms))
            .map(|item| item.id)
    }
}

/// The share of the context window in use, 0 to 100.
pub fn context_percent(value: Option<f64>) -> Option<u8> {
    let value = value.filter(|v| v.is_finite())?;
    Some(value.round().clamp(0.0, 100.0) as u8)
}
