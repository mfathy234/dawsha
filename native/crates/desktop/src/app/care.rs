//! Session care in the window: notes, snoozes and the "when done" rule. A rule fires after a settled turn, runs the
//! project's chosen commands off the window's thread and sends failures back through the same guard every typed
//! message goes through.

use super::panes::resize_all;
use super::prefs::change_settings;
use super::{pr_watch, App, Msg};
use crate::care::{
    self, note_from, rule_footer, should_wake, DoneRule, RuleMemory, RulePass, SessionCare,
    SnoozeChoice,
};
use crate::notify::DoneWatch;
use crate::turns_state::Runner;
use dawsha_core::ids::SessionId;
use dawsha_status::rules::RuleState;
use dawsha_turns::runner::PlannedCheck;
use iced::Task;
use std::collections::{BTreeSet, HashMap};
use std::time::{Duration, Instant};

mod dialogs;
mod rules;

use dialogs::{commands_read, open, pick, save_rule};
use rules::{feed, finished_runs, planned, submit, turns_ended};

/// Electron's beat: a turn is finished after two idle looks this far apart.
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

/// The dialog of session care that is open.
#[derive(Debug, Clone)]
pub enum CareDialog {
    Note {
        session: SessionId,
        title: String,
        text: String,
        written: Option<String>,
    },
    Snooze {
        session: SessionId,
        title: String,
        /// Whether a pull request is known, so "until its checks finish" means something.
        checks: bool,
    },
    Rule {
        session: SessionId,
        title: String,
        /// None while they are being read.
        commands: Option<Vec<(String, String)>>,
        picked: BTreeSet<String>,
        tries: String,
        on_pass: RulePass,
        existing: bool,
    },
}

/// What session care keeps while the window runs.
#[derive(Default)]
pub struct CareState {
    pub dialog: Option<CareDialog>,
    /// Whether the sidebar's Snoozed fold is open.
    pub snoozed_open: bool,
    chains: HashMap<SessionId, Chain>,
    watches: HashMap<SessionId, DoneWatch>,
    runner: Option<Runner>,
    due: Option<Instant>,
    ticket: u64,
    sending: bool,
}

impl CareState {
    /// Input typed into a session ends its rule's chain; focus reports and Dawsha's own rule messages do not.
    pub(super) fn typed(&mut self, session: SessionId, bytes: &[u8]) {
        if self.sending || bytes == b"\x1b[I" || bytes == b"\x1b[O" {
            return;
        }
        self.stop(session);
    }

    fn stop(&mut self, session: SessionId) {
        if self.chains.remove(&session).is_some() {
            if let Some(held) = self.runner.as_ref() {
                held.runner.stop(&run_key(session));
            }
        }
    }
}

/// What the person does, and what the background work answers.
#[derive(Debug, Clone)]
pub enum CareMsg {
    Note(SessionId),
    Snooze(SessionId),
    Rule(SessionId),
    NoteText(String),
    NoteSave,
    SnoozePick(SnoozeChoice),
    CommandsRead(SessionId, Result<Vec<(String, String)>, String>),
    Pick(String, bool),
    Tries(String),
    Pass(String),
    RuleSave,
    RuleOff,
    Cancel,
    Planned(SessionId, u64, Result<Vec<PlannedCheck>, String>),
    Submit(SessionId, u64),
    Wake(SessionId),
    FoldSnoozed,
    Delivered(Result<(), String>),
}

fn msg(message: CareMsg) -> Msg {
    Msg::Care(message)
}

fn run_key(session: SessionId) -> String {
    format!("rule-{}", session.0)
}

fn index_of(app: &App, session: SessionId) -> Option<usize> {
    app.panes.iter().position(|p| p.snapshot.session == session)
}

/// The key a session's care is saved under; None until the supervisor has said how it started.
fn key_of(app: &App, index: usize) -> Option<String> {
    let pane = app.panes.get(index)?;
    let launch = pane.launch.as_ref()?;
    Some(crate::app::files::scm::baseline_key(
        pane.snapshot.session,
        launch.started_at,
    ))
}

impl App {
    /// What is remembered about the pane at `index`.
    pub fn care_of(&self, index: usize) -> Option<&SessionCare> {
        if self.settings.session_care.is_empty() {
            return None;
        }
        self.settings.session_care.get(&key_of(self, index)?)
    }

    /// Whether the pane is out of sight until it matters again.
    pub fn snoozed(&self, index: usize) -> bool {
        self.care_of(index)
            .is_some_and(|care| care.snooze.is_some())
    }

    /// The panes that are not snoozed, in order.
    pub fn shown_panes(&self) -> Vec<usize> {
        (0..self.panes.len())
            .filter(|&index| !self.snoozed(index))
            .collect()
    }

    /// The footer's line about the pane's rule, and whether it reports a failure.
    pub fn rule_line(&self, index: usize) -> Option<(String, bool)> {
        let rule = self.care_of(index)?.rule.as_ref()?;
        let chain = self
            .care
            .chains
            .get(&self.panes.get(index)?.snapshot.session);
        if let Some(error) = chain.and_then(|chain| chain.error.clone()) {
            return Some((error, true));
        }
        let memory = chain.map_or_else(RuleMemory::default, |chain| chain.memory);
        Some((rule_footer(memory, rule), false))
    }
}

/// Changes one session's care and saves it. Care of sessions that are gone is dropped.
fn change(app: &mut App, session: SessionId, apply: impl FnOnce(&mut SessionCare)) -> bool {
    let Some(key) = index_of(app, session).and_then(|index| key_of(app, index)) else {
        app.status = "That session is gone.".into();
        return false;
    };
    let open: BTreeSet<String> = (0..app.panes.len())
        .filter_map(|index| key_of(app, index))
        .collect();
    change_settings(app, move |settings| {
        settings.session_care.retain(|held, _| open.contains(held));
        let mut care = settings.session_care.remove(&key).unwrap_or_default();
        apply(&mut care);
        if !care.is_empty() {
            settings.session_care.insert(key, care);
        }
    });
    true
}

fn name_of(app: &App, session: SessionId) -> String {
    index_of(app, session).map_or_else(
        || "The session".into(),
        |index| app.panes[index].name.clone(),
    )
}

/// Sets or removes a session's rule. A new rule only sees turns that end after this.
pub fn set_rule(app: &mut App, session: SessionId, rule: Option<DoneRule>) {
    app.care.stop(session);
    app.care.watches.remove(&session);
    if change(app, session, |care| care.rule = rule) {
        super::live_info::sync_footers(app);
    }
}

/// Puts a session out of sight and moves the focus off it.
pub fn snooze(app: &mut App, session: SessionId, choice: SnoozeChoice) {
    let snooze = choice.snooze(crate::services::now_millis());
    let label = snooze.label.to_lowercase();
    if !change(app, session, |care| care.snooze = Some(snooze)) {
        return;
    }
    if app.sessions.peek == Some(session.0) {
        app.sessions.peek = None;
    }
    let focused = app.panes.get(app.focused).map(|p| p.snapshot.session);
    if focused == Some(session) {
        if let Some(&next) = app.shown_panes().first() {
            app.focused = next;
        }
    }
    app.status = format!("{} snoozed: {label}.", name_of(app, session));
    resize_all(app);
}

/// Going to a snoozed session on purpose brings it back at once.
pub(super) fn focusing(app: &mut App, index: usize) {
    if app.snoozed(index) {
        if let Some(session) = app.panes.get(index).map(|p| p.snapshot.session) {
            wake(app, session);
        }
    }
}

fn wake(app: &mut App, session: SessionId) -> bool {
    let woke = change(app, session, |care| care.snooze = None);
    if woke {
        resize_all(app);
    }
    woke
}

pub(super) fn update(app: &mut App, message: CareMsg) -> Task<Msg> {
    match message {
        CareMsg::Note(session) | CareMsg::Snooze(session) | CareMsg::Rule(session) => {
            return open(app, session, &message);
        }
        CareMsg::NoteText(typed) => {
            if let Some(CareDialog::Note { text, .. }) = app.care.dialog.as_mut() {
                *text = typed;
            }
        }
        CareMsg::NoteSave => {
            if let Some(CareDialog::Note { session, text, .. }) = &app.care.dialog {
                if text.chars().count() > care::NOTE_MAX {
                    return Task::none();
                }
                let (session, note) = (*session, note_from(text, crate::services::now_millis()));
                app.care.dialog = None;
                change(app, session, |care| care.note = note);
            }
        }
        CareMsg::SnoozePick(choice) => {
            if let Some(CareDialog::Snooze { session, .. }) = app.care.dialog.take() {
                snooze(app, session, choice);
            }
        }
        CareMsg::CommandsRead(asked, result) => commands_read(app, asked, result),
        CareMsg::Pick(id, on) => pick(app, id, on),
        CareMsg::Tries(typed) => {
            if let Some(CareDialog::Rule { tries, .. }) = app.care.dialog.as_mut() {
                *tries = typed.chars().filter(char::is_ascii_digit).take(2).collect();
            }
        }
        CareMsg::Pass(id) => {
            if let Some(CareDialog::Rule { on_pass, .. }) = app.care.dialog.as_mut() {
                *on_pass = RulePass::from_id(&id);
            }
        }
        CareMsg::RuleSave => save_rule(app),
        CareMsg::RuleOff => {
            if let Some(CareDialog::Rule { session, .. }) = app.care.dialog.take() {
                set_rule(app, session, None);
            }
        }
        CareMsg::Cancel => app.care.dialog = None,
        CareMsg::Planned(session, ticket, result) => planned(app, session, ticket, result),
        CareMsg::Submit(session, ticket) => submit(app, session, ticket),
        CareMsg::Wake(session) => {
            if wake(app, session) {
                app.status = format!("{} is back.", name_of(app, session));
            }
        }
        CareMsg::FoldSnoozed => app.care.snoozed_open = !app.care.snoozed_open,
        CareMsg::Delivered(result) => {
            if let Err(error) = result {
                app.status = error;
            }
        }
    }
    Task::none()
}

/// Watches the turns of the sessions with a rule and brings snoozed ones back.
pub fn tick(app: &mut App, now: Instant) -> Task<Msg> {
    let mut tasks: Vec<Task<Msg>> = finished_runs(app)
        .into_iter()
        .map(|(session, event)| feed(app, session, event))
        .collect();
    if app.care.due.is_some_and(|due| now < due) {
        return Task::batch(tasks);
    }
    app.care.due = Some(now + TICK);
    if app.settings.session_care.is_empty() && app.care.chains.is_empty() {
        return Task::batch(tasks);
    }
    wake_due(app);
    tasks.extend(turns_ended(app));
    Task::batch(tasks)
}

/// Ends the snoozes that are over, and keeps the focus off a pane that is out of sight.
fn wake_due(app: &mut App) {
    let now = crate::services::now_millis();
    let mut due = Vec::new();
    for (index, pane) in app.panes.iter().enumerate() {
        let Some(snooze) = app.care_of(index).and_then(|care| care.snooze.as_ref()) else {
            continue;
        };
        let session = pane.snapshot.session;
        let pr = app.pr_watch.states.get(&pr_watch::key_of(session));
        let pending = pr.map(|pr| pr.pending > 0 || pr.phase == "running");
        let lost = snooze.kind == care::SnoozeKind::Checks && pr.is_none();
        let needs = pane.activity == Some(RuleState::Blocked);
        if lost || should_wake(snooze, now, needs, pending) {
            due.push(session);
        }
    }
    let mut names = Vec::new();
    for session in due {
        if wake(app, session) {
            names.push(name_of(app, session));
        }
    }
    match names.as_slice() {
        [] => {}
        [one] => app.status = format!("{one} is back."),
        many => app.status = format!("{} snoozed sessions are back.", many.len()),
    }
    if app.snoozed(app.focused) {
        if let Some(&next) = app.shown_panes().first() {
            app.focused = next;
            resize_all(app);
        }
    }
}
