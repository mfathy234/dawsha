//! The "when done" rule in the window: it fires after a settled turn, runs the project's chosen commands off the
//! window's thread and sends failures back through the same guard every typed message goes through.

use super::{App, Msg};
use crate::notify::DoneWatch;
use crate::turns_state::Runner;
use crate::when_done::{is_report, rule_footer, DoneRule, RuleMemory, RulePass};
use dawsha_core::ids::SessionId;
use dawsha_turns::runner::PlannedCheck;
use iced::Task;
use std::collections::{BTreeSet, HashMap};
use std::time::{Duration, Instant};

mod dialogs;
mod rules;

use dialogs::{commands_read, open, pick, save_rule};
use rules::{feed, finished_runs, planned, submit, turns_ended};

/// Dawsha 1's beat: a turn is finished after two idle looks this far apart.
const TICK: Duration = Duration::from_millis(700);

const NETWORK: &str = "Checks cannot run in a network folder.";

/// One rule's chain while it is under way.
#[derive(Debug, Default)]
struct Chain {
    memory: RuleMemory,
    /// Tells a late answer from the current one.
    ticket: u64,
    run_id: String,
    error: Option<String>,
}

/// The open rule dialog.
#[derive(Debug, Clone)]
pub struct RuleDialog {
    pub session: SessionId,
    pub title: String,
    /// None while they are being read.
    pub commands: Option<Vec<(String, String)>>,
    pub picked: BTreeSet<String>,
    pub tries: String,
    pub on_pass: RulePass,
    pub existing: bool,
}

/// What the rules keep while the window runs.
#[derive(Default)]
pub struct RuleState {
    pub dialog: Option<RuleDialog>,
    chains: HashMap<SessionId, Chain>,
    watches: HashMap<SessionId, DoneWatch>,
    runner: Option<Runner>,
    due: Option<Instant>,
    ticket: u64,
}

impl RuleState {
    fn stop(&mut self, session: SessionId) {
        if self.chains.remove(&session).is_some() {
            if let Some(held) = self.runner.as_ref() {
                held.runner.stop(&run_key(session));
            }
        }
    }
}

/// What the person typed, pasted or sent from a chat box ends the session's chain.
pub(super) fn typed(app: &mut App, session: SessionId, bytes: &[u8]) {
    if !is_report(bytes) {
        app.when_done.stop(session);
    }
}

/// What the person does, and what the background work answers.
#[derive(Debug, Clone)]
pub enum RuleMsg {
    Open(SessionId),
    CommandsRead(SessionId, Result<Vec<(String, String)>, String>),
    Pick(String, bool),
    Tries(String),
    Pass(String),
    Save,
    Off,
    Cancel,
    Planned(SessionId, u64, Result<Vec<PlannedCheck>, String>),
    Submit(SessionId, u64),
    Delivered(Result<(), String>),
}

fn msg(message: RuleMsg) -> Msg {
    Msg::WhenDone(message)
}

fn run_key(session: SessionId) -> String {
    format!("rule-{}", session.0)
}

fn index_of(app: &App, session: SessionId) -> Option<usize> {
    app.panes.iter().position(|p| p.snapshot.session == session)
}

fn name_of(app: &App, session: SessionId) -> String {
    index_of(app, session).map_or_else(
        || "The session".into(),
        |index| app.panes[index].name.clone(),
    )
}

impl App {
    /// The footer's line about the pane's rule, and whether it reports a failure.
    pub fn rule_line(&self, index: usize) -> Option<(String, bool)> {
        let pane = self.panes.get(index)?;
        let rule = pane.mine.rule.as_ref()?;
        let chain = self.when_done.chains.get(&pane.snapshot.session);
        if let Some(error) = chain.and_then(|chain| chain.error.clone()) {
            return Some((error, true));
        }
        let memory = chain.map_or_else(RuleMemory::default, |chain| chain.memory);
        Some((rule_footer(memory, rule), false))
    }
}

/// Sets or removes a session's rule. A new rule only sees turns that end after this.
pub fn set_rule(app: &mut App, session: SessionId, rule: Option<DoneRule>) {
    app.when_done.stop(session);
    app.when_done.watches.remove(&session);
    super::care::change(app, session.0, |mine| mine.rule = rule);
    super::live_info::sync_footers(app);
}

pub(super) fn update(app: &mut App, message: RuleMsg) -> Task<Msg> {
    match message {
        RuleMsg::Open(session) => return open(app, session),
        RuleMsg::CommandsRead(asked, result) => commands_read(app, asked, result),
        RuleMsg::Pick(id, on) => pick(app, id, on),
        RuleMsg::Tries(typed) => {
            if let Some(dialog) = app.when_done.dialog.as_mut() {
                dialog.tries = typed.chars().filter(char::is_ascii_digit).take(2).collect();
            }
        }
        RuleMsg::Pass(id) => {
            if let Some(dialog) = app.when_done.dialog.as_mut() {
                dialog.on_pass = RulePass::from_id(&id);
            }
        }
        RuleMsg::Save => save_rule(app),
        RuleMsg::Off => {
            if let Some(dialog) = app.when_done.dialog.take() {
                set_rule(app, dialog.session, None);
            }
        }
        RuleMsg::Cancel => app.when_done.dialog = None,
        RuleMsg::Planned(session, ticket, result) => planned(app, session, ticket, result),
        RuleMsg::Submit(session, ticket) => submit(app, session, ticket),
        RuleMsg::Delivered(result) => {
            if let Err(error) = result {
                app.status = error;
            }
        }
    }
    Task::none()
}

/// Watches the turns of the sessions with a rule.
pub fn tick(app: &mut App, now: Instant) -> Task<Msg> {
    let mut tasks: Vec<Task<Msg>> = finished_runs(app)
        .into_iter()
        .map(|(session, event)| feed(app, session, event))
        .collect();
    if app.when_done.due.is_some_and(|due| now < due) {
        return Task::batch(tasks);
    }
    app.when_done.due = Some(now + TICK);
    let ruled = app.panes.iter().any(|pane| pane.mine.rule.is_some());
    if !ruled && app.when_done.chains.is_empty() {
        return Task::batch(tasks);
    }
    tasks.extend(turns_ended(app));
    Task::batch(tasks)
}
