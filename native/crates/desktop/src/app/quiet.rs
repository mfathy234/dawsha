//! What a pane shows besides its terminal: the recap line, and in Quiet panes the plan and the line about the last
//! reply. A change in any of them gives the terminal the rows that are left.

use super::panes::resize_all;
use super::turns::{store_snapshot, TurnMsg};
use super::{App, Msg};
use crate::turn_cards::{summaries, TurnSummary};
use dawsha_core::ids::SessionId;
use iced::Task;
use std::collections::{BTreeMap, HashMap, HashSet};
use std::time::{Duration, Instant};

const SCREEN_EVERY: Duration = Duration::from_secs(2);
const WORKING_EVERY: Duration = Duration::from_secs(3);
const IDLE_EVERY: Duration = Duration::from_secs(12);
/// The part the reply cards are kept under, apart from the chat's own parts.
const PART: usize = usize::MAX;

pub const RECAP_HEIGHT: f32 = 22.0;
pub const PLAN_HEIGHT: f32 = 24.0;
pub const REPLY_HEIGHT: f32 = 40.0;
pub const CARRY_HEIGHT: f32 = 28.0;
pub use crate::ui::pane::{QUIET_HEADER, QUIET_MARGIN as BODY_MARGIN};

/// One pane's last reply as last read.
#[derive(Debug, Clone, Default)]
pub struct Reply {
    pub summary: Option<TurnSummary>,
    read_at: Option<Instant>,
    /// The agent was at work at the last read, so its finished reply is still to be read.
    worked: bool,
    asked: Option<String>,
    reading: bool,
}

#[derive(Debug, Default)]
pub struct QuietState {
    pub recaps: HashMap<SessionId, String>,
    pub replies: HashMap<SessionId, Reply>,
    /// The pane whose "Commit this reply" box is open.
    pub commit: Option<SessionId>,
    screen_at: Option<Instant>,
    /// Agents just started that Settings open as Chat, until their pane appears.
    opening: Vec<crate::pane::Kind>,
    /// A pane that should open as Chat now.
    chat_now: bool,
    /// The height each pane last gave away, to know when to resize.
    taken: HashMap<SessionId, u32>,
}

/// What one read of a pane's log gives.
#[derive(Debug, Clone)]
pub struct ReplyRead {
    /// The newest user message.
    asked: Option<String>,
    summary: Option<TurnSummary>,
    refs: BTreeMap<String, String>,
}

#[derive(Debug, Clone)]
pub enum QuietMsg {
    Read(SessionId, Result<ReplyRead, String>),
    Commit(SessionId),
    Close,
}

/// The parts above and below a pane's terminal, in pixels.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct Chrome {
    pub header: f32,
    pub recap: f32,
    pub plan: f32,
    pub carry: f32,
    pub reply: f32,
    pub margin: f32,
}

impl Chrome {
    /// The rows' room taken besides the header the grid already counts.
    pub fn extra_height(self) -> f32 {
        self.header - crate::theme::PANE_HEADER
            + self.recap
            + self.plan
            + self.carry
            + self.reply
            + self.margin
    }
}

/// The recap line of a session, when the setting shows one.
pub fn recap(app: &App, session: SessionId) -> Option<&str> {
    app.quiet
        .recaps
        .get(&session)
        .filter(|_| app.settings.more.show_recap)
        .map(String::as_str)
}

/// Whether the pane says what its session started with, until a recap takes the line.
fn started(app: &App, session: SessionId) -> bool {
    super::knowledge_started::started(app, session).is_some()
}

/// The plan of a quiet pane while steps are left: done, total and the step now.
pub fn plan(app: &App, session: SessionId) -> Option<(usize, usize, &str)> {
    let progress = app
        .todo_feed
        .get(&session)
        .filter(|_| app.settings.appearance.quiet())?;
    (progress.total > 0 && progress.done < progress.total).then_some((
        progress.done,
        progress.total,
        progress.current.as_str(),
    ))
}

/// The reset a pane says it continues at; its chat says it on the limit card instead.
pub fn carry(app: &App, session: SessionId) -> Option<i64> {
    let at = app.carry_on.limits.waiting_until(session)?;
    (!app.chat.shown(session)).then_some(at)
}

pub fn chrome(app: &App, session: SessionId) -> Chrome {
    let quiet = app.settings.appearance.quiet();
    let agent = app
        .panes
        .iter()
        .any(|pane| pane.snapshot.session == session && pane.kind.agent().is_some());
    Chrome {
        header: if quiet {
            QUIET_HEADER
        } else {
            crate::theme::PANE_HEADER
        },
        // The line a session starts with stands where its recap comes later, so the pane keeps its rows.
        recap: match recap(app, session).is_some() || started(app, session) {
            true => RECAP_HEIGHT,
            false => 0.0,
        },
        plan: plan(app, session).map_or(0.0, |_| PLAN_HEIGHT),
        carry: carry(app, session).map_or(0.0, |_| CARRY_HEIGHT),
        reply: if quiet && agent { REPLY_HEIGHT } else { 0.0 },
        margin: if quiet { BODY_MARGIN } else { 0.0 },
    }
}

/// A new session of an agent that Settings open as Chat was asked for.
pub(super) fn starting(app: &mut App, kind: crate::pane::Kind, chat: Option<bool>) {
    if chat.unwrap_or_else(|| app.settings.more.chat_views.chat(kind)) {
        app.quiet.opening.push(kind);
    }
}

/// A new pane appeared and has the focus.
pub(super) fn appeared(app: &mut App, kind: crate::pane::Kind) {
    if let Some(at) = app.quiet.opening.iter().position(|k| *k == kind) {
        app.quiet.opening.remove(at);
        app.quiet.chat_now = super::sessions::is_sessions(app.layout);
    }
}

pub(super) fn tick(app: &mut App, now: Instant) -> Task<Msg> {
    super::drawer::prune(app);
    if std::mem::take(&mut app.quiet.chat_now) {
        return super::update(app, Msg::SetLayout(super::Layout::Chat));
    }
    if app
        .quiet
        .screen_at
        .is_some_and(|at| now.duration_since(at) < SCREEN_EVERY)
    {
        return Task::none();
    }
    app.quiet.screen_at = Some(now);
    let live: HashSet<SessionId> = app.panes.iter().map(|p| p.snapshot.session).collect();
    app.quiet.recaps.retain(|id, _| live.contains(id));
    app.quiet.replies.retain(|id, _| live.contains(id));
    for pane in app.panes.iter().filter(|p| p.kind.agent().is_some()) {
        let lines: Vec<String> = pane.reading_lines();
        let found = crate::recap::from_screen(&lines);
        // A screen with only a tool call on it keeps the line it had.
        if !found.is_empty() && pane.offset == 0 {
            app.quiet.recaps.insert(pane.snapshot.session, found);
        }
    }
    let reads = read_replies(app, now);
    sync(app);
    reads
}

/// Resizes the terminals when a line under or over one came or went.
pub(super) fn sync(app: &mut App) {
    let taken: HashMap<SessionId, u32> = app
        .panes
        .iter()
        .map(|pane| pane.snapshot.session)
        .map(|id| (id, chrome(app, id).extra_height() as u32))
        .collect();
    if taken != app.quiet.taken {
        app.quiet.taken = taken;
        resize_all(app);
    }
}

fn read_replies(app: &mut App, now: Instant) -> Task<Msg> {
    if !app.settings.appearance.quiet() {
        return Task::none();
    }
    let mut tasks = Vec::new();
    for (index, _) in app.visible() {
        let Some(pane) = app.panes.get(index) else {
            continue;
        };
        let session = pane.snapshot.session;
        let Some(request) = super::session::request_for(pane) else {
            continue;
        };
        let working = pane.activity == Some(dawsha_status::rules::RuleState::Working);
        let held = app.quiet.replies.entry(session).or_default();
        let every = if working || held.worked {
            WORKING_EVERY
        } else {
            IDLE_EVERY
        };
        if held.reading
            || held
                .read_at
                .is_some_and(|at| now.duration_since(at) < every)
        {
            continue;
        }
        held.reading = true;
        held.read_at = Some(now);
        held.worked = working;
        let homes = app.locations.sessions.clone();
        tasks.push(crate::work::perform(
            async move { read(homes, request) },
            move |result| Msg::Quiet(QuietMsg::Read(session, result)),
        ));
    }
    Task::batch(tasks)
}

fn read(
    homes: Option<dawsha_sessions::SessionHomes>,
    request: dawsha_timeline::log_tail::LogRequest,
) -> Result<ReplyRead, String> {
    let folder = request.folder.clone();
    let session = request.session_id.clone().unwrap_or_default();
    let log = crate::chat_log::read_log(homes.as_ref(), Some(request), None)?;
    let ids: Vec<String> = log
        .turns
        .iter()
        .filter(|turn| turn.role == "user" && !turn.id.is_empty())
        .map(|turn| turn.id.clone())
        .collect();
    let asked = ids.last().cloned();
    let summary = summaries(&log.turns)
        .pop()
        .filter(|summary| asked.as_ref() == Some(&summary.key));
    let refs = match &summary {
        Some(_) => super::turns::checkpoint_refs(&folder, &session, &ids),
        None => BTreeMap::new(),
    };
    Ok(ReplyRead {
        asked,
        summary,
        refs,
    })
}

pub(super) fn update(app: &mut App, message: QuietMsg) -> Task<Msg> {
    match message {
        QuietMsg::Read(session, result) => {
            let Some(held) = app.quiet.replies.get_mut(&session) else {
                return Task::none();
            };
            held.reading = false;
            let Ok(read) = result else {
                return Task::none();
            };
            // The first read only learns what is there; a later new message is kept as a restore point.
            let fresh = held.asked.is_some() && held.asked != read.asked;
            held.asked.clone_from(&read.asked);
            held.summary.clone_from(&read.summary);
            app.turns.rewind.refs.extend(read.refs);
            if let Some(summary) = read.summary {
                app.turns
                    .summaries
                    .insert((session, Some(PART)), vec![summary]);
            }
            match read.asked.filter(|_| fresh) {
                Some(id) => store_snapshot(app, session, id, 0),
                None => Task::none(),
            }
        }
        QuietMsg::Commit(session) => {
            let key = app
                .quiet
                .replies
                .get(&session)
                .and_then(|reply| reply.summary.as_ref())
                .map(|summary| (session, summary.key.clone()));
            let Some(key) = key else {
                return Task::none();
            };
            app.quiet.commit = Some(session);
            super::turns::update(app, TurnMsg::CommitOpen(key))
        }
        QuietMsg::Close => {
            app.quiet.commit = None;
            Task::none()
        }
    }
}
