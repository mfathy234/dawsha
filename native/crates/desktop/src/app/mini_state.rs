//! What the Mini window holds: the open session's detail, the reply drafts and the New session form.

use super::worktree_flow::start_agent;
use super::{App, Msg};
use crate::chat_compose::{detect_terminal_menu, screen_tail, SCREEN_ROWS};
use crate::pane::{Kind, Pane};
use dawsha_core::ids::SessionId;
use dawsha_core::message::Message;
use iced::Task;
use std::collections::HashMap;
use std::time::{Duration, Instant};

const READ_EVERY: Duration = Duration::from_secs(4);
pub const SENT_FOR: Duration = Duration::from_secs(2);
/// The longest reply and the longest first message.
pub const SEND_MAX: usize = 8000;
const REPLY_LINES: usize = 3;
const LINE_MAX: usize = 200;
const ASKED_MAX: usize = 400;

/// The last exchange of a session and the files its agent changed.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct Exchange {
    pub asked: String,
    pub reply: Vec<String>,
    pub files: usize,
    pub added: u64,
    pub removed: u64,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct StartForm {
    pub folder: Option<String>,
    pub agent: Kind,
    pub text: String,
    pub projects_open: bool,
}

#[derive(Debug, Default)]
pub struct MiniUi {
    /// The session whose detail is shown.
    pub selected: Option<SessionId>,
    /// Unsent replies, one for each session.
    pub drafts: HashMap<SessionId, String>,
    pub exchange: Option<(SessionId, Exchange)>,
    pub read_at: Option<Instant>,
    pub reading: bool,
    pub terminal_open: bool,
    /// When a reply was last sent, for the "Sent" note.
    pub sent: Option<(SessionId, Instant)>,
    pub start: Option<StartForm>,
    /// The session whose typed reply was left unsent because it asked something.
    pub held: Option<SessionId>,
    /// How often the window moved or was resized since its place was last written.
    pub moves: u32,
}

impl MiniUi {
    pub fn draft(&self) -> &str {
        self.selected
            .and_then(|session| self.drafts.get(&session))
            .map_or("", String::as_str)
    }
}

#[derive(Debug, Clone)]
pub enum MiniMsg {
    ExchangeLoaded(SessionId, Exchange),
    ToggleTerminal,
    StartProjects,
    StartFolder(String),
    StartAgent(Kind),
    StartText(String),
    StartSubmit,
    /// Press Enter after a typed reply.
    Enter(SessionId),
    /// The window's top was pressed: move the window with the pointer.
    Drag,
    /// An edge or corner was pressed.
    Resize(iced::window::Direction),
    /// The new window exists, as this system handle.
    Placed(u64),
    /// The window has not moved since this change.
    Rested(u32),
}

pub(super) fn select(app: &mut App, session: Option<SessionId>) -> Task<Msg> {
    app.mini.selected = session.filter(|session| {
        app.panes
            .iter()
            .any(|pane| pane.snapshot.session == *session)
    });
    app.mini.terminal_open = false;
    app.mini.start = None;
    app.mini.read_at = None;
    read(app, Instant::now())
}

pub(super) fn draft(app: &mut App, text: String) {
    let Some(session) = app.mini.selected else {
        return;
    };
    if text.chars().count() > SEND_MAX {
        app.status = "Messages must be 8,000 characters or fewer.".into();
        return;
    }
    if text.is_empty() {
        app.mini.drafts.remove(&session);
    } else {
        app.mini.drafts.insert(session, text);
    }
}

/// Why a reply cannot be sent to this session, when it cannot.
pub fn send_blocked(app: &App, session: SessionId) -> Option<&'static str> {
    let Some(pane) = app.panes.iter().find(|p| p.snapshot.session == session) else {
        return Some("That session is no longer open.");
    };
    if pane.ended() {
        Some("This session has exited.")
    } else if pane.kind.agent().is_none() {
        Some("Only an agent session takes a message here.")
    } else if asks(pane) {
        Some("Answer the request above first.")
    } else {
        None
    }
}

/// Types the open session's draft into it, then presses Enter after the agent's paste delay. The draft stays
/// whenever it could not be sent.
pub(super) fn send(app: &mut App) -> Task<Msg> {
    let Some(session) = app.mini.selected else {
        return Task::none();
    };
    if let Some(reason) = send_blocked(app, session) {
        app.status = reason.into();
        return Task::none();
    }
    let Some(kind) = app
        .panes
        .iter()
        .find(|p| p.snapshot.session == session)
        .map(|p| p.kind)
    else {
        return Task::none();
    };
    let Some(bytes) = crate::chat::composer_bytes(app.mini.draft()) else {
        return Task::none();
    };
    let linked = app.link.is_some();
    app.status.clear();
    super::when_done::typed(app, session, &bytes);
    app.send(Message::Input { session, bytes });
    if linked && app.link.is_none() {
        app.status = "The message was not sent. It is still in the box.".into();
        return Task::none();
    }
    app.mini.drafts.remove(&session);
    app.mini.sent = Some((session, Instant::now()));
    app.mini.held = None;
    super::chat::submit_later(session, kind).map(|message| match message {
        Msg::ChatSubmit(session) => Msg::Mini(MiniMsg::Enter(session)),
        other => other,
    })
}

/// The Enter after a reply. A question or a menu that came up since the text was typed keeps it unsent.
fn enter(app: &mut App, session: SessionId) {
    let asked = app
        .panes
        .iter()
        .find(|p| p.snapshot.session == session && !p.ended())
        .is_some_and(asks);
    if asked {
        app.mini.sent = None;
        app.mini.held = Some(session);
        app.status = "Not sent: the session asked something. Your text is in its prompt.".into();
        return;
    }
    super::chat::submit(app, session);
}

/// Whether the agent's screen shows a question, an approval or a menu that typing would answer.
fn asks(pane: &Pane) -> bool {
    super::pr_watch::refusal_of(pane).is_some()
        || crate::mini::permission_prompt(pane).is_some()
        || detect_terminal_menu(&screen_tail(&pane.reading_lines(), SCREEN_ROWS))
}

pub(super) fn update_mini(app: &mut App, message: MiniMsg) -> Task<Msg> {
    match message {
        MiniMsg::ExchangeLoaded(session, exchange) => {
            app.mini.reading = false;
            app.mini.exchange = Some((session, exchange));
        }
        MiniMsg::ToggleTerminal => app.mini.terminal_open = !app.mini.terminal_open,
        MiniMsg::StartProjects => {
            if let Some(form) = &mut app.mini.start {
                form.projects_open = !form.projects_open;
            }
        }
        MiniMsg::StartFolder(folder) => {
            if let Some(form) = &mut app.mini.start {
                form.folder = Some(folder);
                form.projects_open = false;
            }
        }
        MiniMsg::StartAgent(agent) => {
            if let Some(form) = &mut app.mini.start {
                form.agent = agent;
            }
        }
        MiniMsg::StartText(text) => {
            if let Some(form) = &mut app.mini.start {
                if text.chars().count() <= SEND_MAX {
                    form.text = text;
                }
            }
        }
        MiniMsg::StartSubmit => submit(app),
        MiniMsg::Enter(session) => enter(app, session),
        MiniMsg::Drag => return super::windows::drag_mini(app),
        MiniMsg::Resize(edge) => return super::windows::resize_mini(app, edge),
        MiniMsg::Placed(window) => dawsha_winsafe::keep_on_screen(window),
        MiniMsg::Rested(moves) if moves == app.mini.moves => {
            return super::windows::mini_rested(app)
        }
        MiniMsg::Rested(_) => {}
    }
    Task::none()
}

/// The agents that can be started: the installed ones, or all three until that is known.
pub fn agents() -> Vec<Kind> {
    let installed = crate::home_limits::installed();
    [Kind::Claude, Kind::Codex, Kind::Antigravity]
        .into_iter()
        .filter(|kind| installed.is_none_or(|names| names.contains(&kind.label())))
        .collect()
}

/// Shows the New session form in place of the list.
pub(super) fn open_start(app: &mut App) {
    app.mini.selected = None;
    app.mini.start = Some(new_form(app));
}

fn new_form(app: &App) -> StartForm {
    StartForm {
        folder: app
            .settings
            .folder
            .clone()
            .or_else(|| app.settings.project_folders().into_iter().next()),
        agent: agents().first().copied().unwrap_or(Kind::Claude),
        text: String::new(),
        projects_open: false,
    }
}

fn submit(app: &mut App) {
    let Some(form) = app.mini.start.take() else {
        return;
    };
    let index = super::LAUNCHERS
        .iter()
        .position(|(kind, _, _)| *kind == form.agent);
    let (Some(folder), Some(index)) = (form.folder.clone(), index) else {
        app.mini.start = Some(form);
        return;
    };
    let words = form.text.trim().to_string();
    start_agent(app, index, folder, (!words.is_empty()).then_some(words));
}

/// Reads the open session's log while its detail shows.
pub(super) fn tick(app: &mut App, now: Instant) -> Task<Msg> {
    if let Some(session) = app.mini.selected {
        if !app.panes.iter().any(|p| p.snapshot.session == session) {
            app.mini.selected = None;
        }
    }
    if app.mini_window.is_none() {
        return Task::none();
    }
    read(app, now)
}

fn read(app: &mut App, now: Instant) -> Task<Msg> {
    let due = app
        .mini
        .read_at
        .is_none_or(|at| now.saturating_duration_since(at) >= READ_EVERY);
    let Some(session) = app.mini.selected.filter(|_| due && !app.mini.reading) else {
        return Task::none();
    };
    let Some(request) = app
        .panes
        .iter()
        .find(|p| p.snapshot.session == session)
        .and_then(super::session::request_for)
    else {
        return Task::none();
    };
    app.mini.reading = true;
    app.mini.read_at = Some(now);
    let homes = app.locations.sessions.clone();
    crate::work::perform(
        async move {
            crate::chat_log::read_log(homes.as_ref(), Some(request), None)
                .map(|log| exchange(&log.turns))
                .unwrap_or_default()
        },
        move |exchange| Msg::Mini(MiniMsg::ExchangeLoaded(session, exchange)),
    )
}

/// The last message the person sent, the first lines of the agent's last reply and what its edits changed.
pub fn exchange(turns: &[dawsha_chat::Turn]) -> Exchange {
    let asked = turns
        .iter()
        .rev()
        .filter(|turn| turn.role == "user")
        .map(|turn| turn.text.split_whitespace().collect::<Vec<_>>().join(" "))
        .find(|text| !text.is_empty())
        .map_or_else(String::new, |text| cut(&text, ASKED_MAX));
    let reply = turns
        .iter()
        .rev()
        .filter(|turn| turn.role == "assistant")
        .map(|turn| reply_lines(&turn.text))
        .find(|lines| !lines.is_empty())
        .unwrap_or_default();
    let mut files = std::collections::HashSet::new();
    let (mut added, mut removed) = (0, 0);
    for call in turns.iter().filter_map(|turn| turn.tool.as_deref()) {
        if call.change.is_some() && !call.failed {
            files.insert(call.path.clone().unwrap_or_else(|| call.target.clone()));
            added += call.added;
            removed += call.removed;
        }
    }
    Exchange {
        asked,
        reply,
        files: files.len(),
        added,
        removed,
    }
}

fn cut(text: &str, max: usize) -> String {
    if text.chars().count() <= max {
        return text.to_string();
    }
    let kept: String = text.chars().take(max - 1).collect();
    format!("{kept}…")
}

/// A reply as plain lines: code blocks and markdown marks left out.
fn reply_lines(text: &str) -> Vec<String> {
    let mut fenced = false;
    let mut lines = Vec::new();
    for raw in text.lines() {
        let line = raw.trim();
        if line.starts_with("```") || line.starts_with("~~~") {
            fenced = !fenced;
            continue;
        }
        let line = line
            .trim_start_matches(['#', '>', '-', '*', '+', ' '])
            .replace(['*', '`'], "");
        if fenced || line.is_empty() {
            continue;
        }
        lines.push(cut(&line, LINE_MAX));
        if lines.len() == REPLY_LINES {
            break;
        }
    }
    lines
}
