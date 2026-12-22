//! "Ask agent": carries one question to a live session, or to one started for it, and never submits it.

mod sources;
pub(super) use sources::{db_error, profiler};

use super::{launch, App, Layout, Msg};
use crate::pane::Kind;
use dawsha_core::ids::SessionId;
use iced::Task;
use std::time::{Duration, Instant};

/// Quiet time after which a new session is ready for text.
const QUIET: Duration = Duration::from_millis(600);
/// The longest wait for quiet once a new session has printed something.
const SETTLE: Duration = Duration::from_secs(3);
/// The longest wait for a new session to print anything.
const SILENT: Duration = Duration::from_secs(15);

/// The pending question, if any, and the source of request ids.
#[derive(Debug, Default)]
pub struct AskState {
    /// The question that has not reached a session yet.
    pub pending: Option<PendingAsk>,
    /// The latest request id handed out.
    pub next_request: u64,
}

/// One question on its way.
#[derive(Debug)]
pub struct PendingAsk {
    /// Ties a started session to this question.
    pub request: u64,
    /// The words to insert.
    pub prompt: String,
    /// The folder the question is about, when known.
    pub folder: Option<String>,
    /// Whether it is about code in the editor, which only goes to an open session.
    pub code: bool,
    /// Where the question is now.
    pub stage: AskStage,
}

/// Where a pending question is.
#[derive(Debug)]
pub enum AskStage {
    /// The session menu is open.
    Picking,
    /// A new session was requested.
    Starting,
    /// The new session runs and is being given time to start.
    Waiting(AskWait),
}

/// Readiness timing of a session started for a question.
#[derive(Debug, Clone, Copy)]
pub struct AskWait {
    /// The new session.
    pub session: SessionId,
    /// When the supervisor reported it.
    pub started: Instant,
    /// When it first printed something.
    pub first_output: Option<Instant>,
    /// When it last printed something.
    pub last_output: Option<Instant>,
}

impl AskState {
    /// The question the session menu is open for.
    pub fn picking(&self) -> Option<&PendingAsk> {
        self.pending
            .as_ref()
            .filter(|ask| matches!(ask.stage, AskStage::Picking))
    }

    fn waiting_for(&mut self, session: SessionId) -> Option<&mut AskWait> {
        match &mut self.pending.as_mut()?.stage {
            AskStage::Waiting(wait) if wait.session == session => Some(wait),
            _ => None,
        }
    }
}

/// The agent's name as the menu and the toast say it.
pub(crate) fn short_name(kind: Kind) -> &'static str {
    match kind {
        Kind::Claude => "Claude",
        other => other.label(),
    }
}

/// The panes that can take a question: the folder's own agents when it has any, otherwise every live one.
pub(crate) fn sessions(app: &App, folder: Option<&str>) -> Vec<usize> {
    let live = super::db::ask_sessions(app);
    let Some(folder) = folder else {
        return live;
    };
    let own: Vec<usize> = live
        .iter()
        .copied()
        .filter(|index| {
            let pane = &app.panes[*index];
            let launched = pane.launch.as_ref().map(|launch| launch.cwd.as_str());
            [pane.folder.as_deref(), launched]
                .into_iter()
                .flatten()
                .any(|at| same_folder(at, folder))
        })
        .collect();
    if own.is_empty() {
        live
    } else {
        own
    }
}

fn same_folder(left: &str, right: &str) -> bool {
    let clean = |folder: &str| {
        folder
            .replace('\\', "/")
            .trim_end_matches('/')
            .to_lowercase()
    };
    clean(left) == clean(right)
}

/// Takes a new question; it replaces any that is still on its way.
pub(super) fn ask(app: &mut App, prompt: String, folder: Option<String>, code: bool) -> Task<Msg> {
    app.ask.next_request = app.ask.next_request.saturating_add(1);
    let request = app.ask.next_request;
    app.ask.pending = None;
    let open = sessions(app, folder.as_deref());
    if let [only] = open[..] {
        return deliver(app, only, &prompt, code);
    }
    if open.is_empty() && code {
        app.status = "Open a session first.".into();
        return Task::none();
    }
    app.ask.pending = Some(PendingAsk {
        request,
        prompt,
        folder,
        code,
        stage: AskStage::Picking,
    });
    Task::none()
}

/// Inserts the question into the pane, unsent, through the typed text guard.
fn deliver(app: &mut App, index: usize, prompt: &str, code: bool) -> Task<Msg> {
    match super::pr_watch::insert_into_pane(app, index, prompt) {
        Ok(name) => {
            app.focused = index;
            app.status = if code {
                format!("Added the question to {name}. Type what you want to know, then press Enter there.")
            } else {
                format!("Added to {name}. Press Enter there to send it.")
            };
            if crate::view::pip_floats(app.layout) {
                Task::none()
            } else {
                Task::done(Msg::SetLayout(Layout::Focus))
            }
        }
        Err(refusal) => {
            app.status = refusal;
            Task::none()
        }
    }
}

/// The menu's choice of an open session.
pub(super) fn to(app: &mut App, session: SessionId) -> Task<Msg> {
    if app.ask.picking().is_none() {
        return Task::none();
    }
    let Some(ask) = app.ask.pending.take() else {
        return Task::none();
    };
    match app.panes.iter().position(|pane| {
        pane.snapshot.session == session && pane.kind.agent().is_some() && !pane.ended()
    }) {
        Some(index) => deliver(app, index, &ask.prompt, ask.code),
        None => {
            app.status = "That session is not open any more.".into();
            Task::none()
        }
    }
}

/// The menu's choice of a new session, started in the folder the question is about.
pub(super) fn start(app: &mut App, launcher: usize) {
    let Some(ask) = app.ask.pending.as_mut() else {
        return;
    };
    if !matches!(ask.stage, AskStage::Picking) {
        return;
    }
    ask.stage = AskStage::Starting;
    let request = ask.request;
    let cwd = ask
        .folder
        .clone()
        .or_else(|| app.settings.folder.clone())
        .unwrap_or_default();
    let name = super::LAUNCHERS
        .get(launcher)
        .map(|(kind, _, _)| short_name(*kind));
    match launch::spawn_request(app, launcher, Vec::new(), cwd, Some(request)) {
        Some(_) => {
            app.status = format!("Starting a {} session…", name.unwrap_or("new"));
        }
        None => {
            app.ask.pending = None;
            app.status = "The session could not be started.".into();
        }
    }
}

/// Drops the question.
pub(super) fn cancel(app: &mut App) {
    app.ask.pending = None;
}

/// The supervisor's answer to a start made for a question.
pub(super) fn spawned(app: &mut App, request: u64, session: Option<SessionId>) {
    let Some(ask) = app.ask.pending.as_mut() else {
        return;
    };
    if ask.request != request || !matches!(ask.stage, AskStage::Starting) {
        return;
    }
    match session {
        Some(session) => {
            ask.stage = AskStage::Waiting(AskWait {
                session,
                started: Instant::now(),
                first_output: None,
                last_output: None,
            });
        }
        None => {
            app.ask.pending = None;
            app.status = "The session could not be started.".into();
        }
    }
}

/// The pane of a session started for a question appeared: it belongs to the folder it was started in.
pub(super) fn appeared(app: &mut App, index: usize) {
    let Some(pane) = app.panes.get_mut(index) else {
        return;
    };
    if app.ask.waiting_for(pane.snapshot.session).is_none() {
        return;
    }
    if let Some(launch) = pane.launch.as_ref().filter(|launch| !launch.cwd.is_empty()) {
        pane.folder = Some(launch.cwd.clone());
    }
}

/// Notes that the awaited session printed something.
pub(super) fn output(app: &mut App, session: SessionId) {
    if let Some(wait) = app.ask.waiting_for(session) {
        let now = Instant::now();
        wait.first_output.get_or_insert(now);
        wait.last_output = Some(now);
    }
}

/// Drops the question when the session it waits for ends.
pub(super) fn ended(app: &mut App, session: SessionId) {
    if app.ask.waiting_for(session).is_some() {
        app.ask.pending = None;
        app.status = "The new agent session closed before the question was added.".into();
    }
}

/// Delivers the question once the new session has gone quiet, or has had long enough.
pub(super) fn tick(app: &mut App, now: Instant) -> Task<Msg> {
    let Some(AskStage::Waiting(wait)) = app.ask.pending.as_ref().map(|ask| &ask.stage) else {
        return Task::none();
    };
    let wait = *wait;
    let ready = match (wait.first_output, wait.last_output) {
        (Some(first), Some(last)) => {
            now.duration_since(last) >= QUIET || now.duration_since(first) >= SETTLE
        }
        _ => now.duration_since(wait.started) >= SILENT,
    };
    // The result can arrive a moment before the pane does.
    let index = app
        .panes
        .iter()
        .position(|pane| pane.snapshot.session == wait.session);
    let (true, Some(index)) = (ready, index) else {
        return Task::none();
    };
    let Some(ask) = app.ask.pending.take() else {
        return Task::none();
    };
    deliver(app, index, &ask.prompt, ask.code)
}
