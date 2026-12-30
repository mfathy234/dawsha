//! "Switch at a limit" in the window: finds who has room, moves an Orchestrator task or offers the move, and hands a
//! session the person started to another agent only when they say so. No session of the person is ever ended, and nothing
//! is typed to change a model: the new agent is started on it.

use super::orchestrator::git;
use super::{carry_on, orchestrator, pr_watch, App, Msg};
use crate::carry_on::{is_limit_menu, Stop};
use crate::chat_compose::{detect_terminal_menu, limit_of, read_ask};
use crate::limit_switch::{choose, may_move, moment, Facts, How, Known, KNOWN};
use crate::orch::words;
use crate::pane::{Kind, Pane};
use dawsha_core::ids::SessionId;
use dawsha_models::{Maker, Model};
use dawsha_orchestrator::moves::{self, Moved};
use dawsha_orchestrator::{Agent, Run, RunState, Size, TaskState};
use dawsha_status::rules::RuleState;
use iced::Task;
use std::collections::{HashMap, HashSet};
use std::time::{Duration, Instant};

mod example;

const CHECK_EVERY: Duration = Duration::from_secs(5);
/// What a session the person started is told once another agent took it over.
const GO_ON: &str = "continue";

/// What a limit stopped.
#[derive(Debug, Clone, PartialEq, Eq, Hash)]
pub enum Subject {
    Task(String, String),
    Session(SessionId),
}

/// The question "may another agent go on with it", as the card shows it.
#[derive(Debug, Clone)]
pub struct Offer {
    pub subject: Subject,
    /// The reset of the limit, so one limit is asked about once.
    until: i64,
    /// The place in [`KNOWN`] that would take over.
    to: usize,
    pub from_kind: String,
    pub title: String,
    pub body: String,
    pub go: String,
    pub wait: String,
}

/// Another order a session suggests; it waits for the person.
#[derive(Debug, Clone)]
pub struct Suggestion {
    pub order: Vec<usize>,
    pub why: String,
    pub project: String,
}

#[derive(Default)]
pub struct State {
    pub dialog: bool,
    /// The handover the person reads: its title and its words.
    pub handover: Option<(String, String)>,
    pub offers: Vec<Offer>,
    pub suggestion: Option<Suggestion>,
    /// Whether each task's session started with full access. Unknown reads as not.
    access: HashMap<(String, String), bool>,
    /// The tasks whose changed files are being read before they move.
    looking: HashSet<(String, String)>,
    /// The limits already asked about, waited for or said to have nobody.
    settled: HashMap<Subject, i64>,
    /// The resets the sessions' logs end with.
    stopped: HashMap<SessionId, i64>,
    checked: Option<Instant>,
}

/// A task about to move, while its worktree is read.
#[derive(Debug, Clone)]
pub struct Moving {
    run: String,
    task: String,
    until: i64,
    to: usize,
    /// The person said to go on, so "Ask me" has nothing left to ask.
    agreed: bool,
}

#[derive(Debug, Clone)]
pub enum LimitSwitchMsg {
    Open,
    Close,
    /// Moves the entry at a place one up (true) or down.
    Shift(usize, bool),
    Turn(usize, bool),
    How(How),
    UseSuggestion,
    DismissSuggestion,
    /// The title and words of a handover, or none to close it.
    Handover(Option<(String, String)>),
    GoOn(Subject),
    Wait(Subject),
    Looked(Moving, Result<Vec<String>, String>),
    /// Shows a made-up run: "did", "ask" or "order".
    Example(String),
}

fn msg(message: LimitSwitchMsg) -> Msg {
    Msg::LimitSwitch(message)
}

fn now_ms() -> i64 {
    chrono::Utc::now().timestamp_millis()
}

fn pane_of(app: &App, session: SessionId) -> Option<&Pane> {
    app.panes
        .iter()
        .find(|pane| pane.snapshot.session == session)
}

fn kind_named(kind: &str) -> Kind {
    match kind {
        "claude" => Kind::Claude,
        "agy" => Kind::Antigravity,
        _ => Kind::Codex,
    }
}

/// The catalog's model of an entry; none while its agent does not offer it.
fn model_of(app: &App, known: &Known) -> Option<Model> {
    let maker = match known.kind {
        "claude" => Maker::Claude,
        _ => Maker::Codex,
    };
    app.models
        .now()
        .models
        .into_iter()
        .find(|m| m.maker == maker && m.id.to_lowercase().contains(known.model))
}

/// The short name of an agent: the order's own when it is one of it.
pub fn short_of(agent: &Agent) -> String {
    let model = agent.model.as_deref().unwrap_or_default().to_lowercase();
    KNOWN
        .iter()
        .find(|k| k.kind == agent.kind && model.contains(k.model))
        .map_or_else(
            || words::agent_word(agent).to_owned(),
            |k| k.short.to_owned(),
        )
}

/// Whether the readings Dawsha has say this kind of agent is at a limit now.
fn out(app: &App, kind: &str, now: i64) -> bool {
    let runs = &app.orchestrator.runs;
    let tasks = runs.iter().any(|run| {
        run.tasks.iter().any(|task| {
            task.agent.kind == kind
                && matches!(task.state, TaskState::Limited { until } if until.is_none_or(|at| at > now))
        })
    });
    let left = runs
        .iter()
        .any(|run| moves::still_out(run, now).any(|held| held == kind));
    let session = app
        .panes
        .iter()
        // A session on its own account says nothing about the main one.
        .filter(|pane| pane.kind == kind_named(kind) && pane.account.is_none())
        .any(|pane| limit_until(app, pane.snapshot.session, now).is_some());
    let full = |percent: f64, resets_at: Option<i64>| {
        percent >= 100.0 && resets_at.is_none_or(|at| at > now)
    };
    let read = match kind {
        "claude" => app
            .panel
            .accounts
            .view
            .iter()
            .flat_map(|view| view.rows.iter().filter(|row| row.active))
            .flat_map(|row| &row.limits)
            .any(|bar| bar.resets_at.is_some() && full(bar.percent, bar.resets_at)),
        "codex" => app
            .other_limits
            .known
            .as_ref()
            .and_then(|known| known.codex.as_ref())
            .filter(|entry| !crate::home_limits::is_stale(entry, now))
            .is_some_and(|entry| {
                entry
                    .windows
                    .iter()
                    .any(|window| full(window.percent, window.resets_at))
            }),
        _ => false,
    };
    tasks || left || session || read
}

/// Whether an entry's agent is here and at no limit Dawsha knows of.
pub fn has_room(app: &App, known: &Known) -> bool {
    super::start_chat::installed(app, kind_named(known.kind))
        && model_of(app, known).is_some()
        && !out(app, known.kind, now_ms())
}

/// The reset a session waits for, from its log, or from the agent's own reading.
fn limit_until(app: &App, session: SessionId, now: i64) -> Option<i64> {
    let logged = app
        .carry_on
        .limits
        .waiting_until(session)
        .or_else(|| app.limit_switch.stopped.get(&session).copied());
    let read = || {
        let agent = pane_of(app, session)?.agent_session.as_ref()?;
        limit_of(app.live.statuses.get(agent), now)?.resets_at
    };
    logged.filter(|at| *at > now).or_else(read)
}

/// Whether a session waits for its usage limit to end.
pub(super) fn is_limited(app: &App, session: SessionId) -> bool {
    limit_until(app, session, now_ms()).is_some()
}

/// Keeps what a session's log ends with, for sessions Dawsha does not carry on by itself too.
pub(super) fn seen(app: &mut App, session: SessionId, agent: &str, stop: Option<Stop>) {
    let same = pane_of(app, session).is_some_and(|p| p.agent_session.as_deref() == Some(agent));
    match stop.and_then(|stop| stop.resets_at).filter(|_| same) {
        Some(reset) => app.limit_switch.stopped.insert(session, reset),
        None => app.limit_switch.stopped.remove(&session),
    };
}

/// Remembers what a task's session started with.
pub(super) fn started(app: &mut App, run: &str, task: &str, full: bool) {
    let key = (run.to_string(), task.to_string());
    app.limit_switch.access.insert(key, full);
}

fn facts(app: &App, session: SessionId) -> Facts {
    let Some(pane) = pane_of(app, session) else {
        return Facts::default();
    };
    let tail = super::agent_panes::screen_of(app, session, 30);
    // The menu Claude opens at a limit asks for no permission: closing its session chooses nothing.
    let own = is_limit_menu(&tail);
    Facts {
        writing: pane.activity == Some(RuleState::Working),
        question: pr_watch::asks_approval(pane)
            || (!own
                && (pr_watch::refusal_of(pane).is_some()
                    || detect_terminal_menu(&tail)
                    || read_ask(&tail).is_some())),
        drafted: carry_on::drafted(app, session),
    }
}

fn holds(app: &App, run: &str, task: &str, session: SessionId) -> bool {
    !may_move(facts(app, session)) || app.orchestrator.waits_on_question(run, task)
}

fn pick(app: &App, small: bool, from: &Agent) -> Option<&'static Known> {
    let order = &app.settings.limit_switch.order;
    choose(order, small, from, |known| has_room(app, known))
}

fn known_at(known: &Known) -> usize {
    KNOWN.iter().position(|k| k.id == known.id).unwrap_or(0)
}

/// The reset in words, when it was read and not guessed.
fn back(app: &App, session: SessionId, from: &str) -> String {
    let now = now_ms();
    match limit_until(app, session, now) {
        Some(at) => format!(
            "{from} is back {}.",
            moment(at, now, &chrono::Local).trim_start_matches("at ")
        ),
        None => format!("Dawsha does not know when {from} is back."),
    }
}

fn offer(subject: Subject, until: i64, from: &Agent, to: &Known, body: String) -> Offer {
    let name = short_of(from);
    Offer {
        subject,
        until,
        to: known_at(to),
        from_kind: from.kind.clone(),
        title: format!("{name} reached its limit"),
        body,
        go: format!("Go on with {}", to.short),
        wait: format!("Wait for {name}"),
    }
}

/// A task of a run waits at its limit: moves it, asks, or says that nobody has room.
pub(super) fn at_limit(app: &mut App, id: &str, task: &str, session: SessionId) -> Task<Msg> {
    let Some(run) = app.orchestrator.run(id).cloned() else {
        return Task::none();
    };
    let Some(held) = run.task(task).filter(|_| run.state == RunState::Working) else {
        return Task::none();
    };
    let TaskState::Limited { until: Some(until) } = held.state else {
        return Task::none();
    };
    let subject = Subject::Task(id.to_string(), task.to_string());
    let key = (id.to_string(), task.to_string());
    let state = &app.limit_switch;
    if state.looking.contains(&key)
        || state.settled.get(&subject) == Some(&until)
        || holds(app, id, task, session)
    {
        return Task::none();
    }
    if app.models.catalog.is_none() {
        return super::chat_box::read_models(app);
    }
    let from = short_of(&held.agent);
    let Some(to) = pick(app, held.size == Size::Small, &held.agent) else {
        app.limit_switch.settled.insert(subject, until);
        app.status = format!(
            "{} waits for {from}: nobody else in your switch order has room for it.",
            words::cut(&held.title, words::NAME_SHOWN)
        );
        return Task::none();
    };
    if app.settings.limit_switch.how == How::Switch {
        return look(app, &run, task, until, known_at(to), false);
    }
    let done = held.steps.iter().any(|step| step.done);
    let body = format!(
        "{} is {}. {} {} can go on from its notes.",
        words::cut(&held.title, words::NAME_SHOWN),
        if done { "half done" } else { "not done yet" },
        back(app, session, &from),
        to.short
    );
    let asked = offer(subject.clone(), until, &held.agent, to, body);
    app.status = asked.title.clone();
    app.limit_switch.settled.insert(subject, until);
    app.limit_switch.offers.push(asked);
    Task::none()
}

/// Reads what the task changed, off the window's thread, before it moves.
fn look(app: &mut App, run: &Run, task: &str, until: i64, to: usize, agreed: bool) -> Task<Msg> {
    let Some(held) = run.task(task) else {
        return Task::none();
    };
    let folder = held.worktree.clone().zip(held.branch.clone());
    let moving = Moving {
        run: run.id.clone(),
        task: task.to_string(),
        until,
        to,
        agreed,
    };
    app.limit_switch
        .looking
        .insert((moving.run.clone(), moving.task.clone()));
    let run_branch = run.branch.clone();
    crate::work::perform(
        async move {
            match folder {
                Some((worktree, branch)) => git::changed(&worktree, &branch, &run_branch),
                None => Ok(Vec::new()),
            }
        },
        move |files| msg(LimitSwitchMsg::Looked(moving.clone(), files)),
    )
}

/// The files are read: everything is looked at again before the old session ends.
fn looked(app: &mut App, moving: Moving, files: Result<Vec<String>, String>) -> Task<Msg> {
    let Moving {
        run: id,
        task,
        until,
        to,
        agreed,
    } = moving;
    let key = (id.clone(), task.clone());
    app.limit_switch.looking.remove(&key);
    // The setting may have changed while the files were read.
    if !agreed && app.settings.limit_switch.how != How::Switch {
        let session = app.orchestrator.session_of(&id, Some(&task));
        return session.map_or_else(Task::none, |session| at_limit(app, &id, &task, session));
    }
    let files = match files {
        Ok(files) => files,
        Err(error) => {
            app.limit_switch
                .settled
                .insert(Subject::Task(id, task), until);
            app.status = format!("The task was not moved: {error}");
            return Task::none();
        }
    };
    let Some(run) = app.orchestrator.run(&id).cloned() else {
        return Task::none();
    };
    let Some(held) = run.task(&task).filter(|_| run.state == RunState::Working) else {
        return Task::none();
    };
    let session = app.orchestrator.session_of(&id, Some(&task));
    let known = &KNOWN[to];
    let Some(model) = model_of(app, known).filter(|_| has_room(app, known)) else {
        let why = format!("{} has no room now.", known.short);
        return not_moved(app, id, task, &why);
    };
    if session.is_none_or(|session| holds(app, &id, &task, session)) {
        return not_moved(
            app,
            id,
            task,
            "its session is writing, asking or has unsent text.",
        );
    }
    let from = short_of(&held.agent);
    let moved = Moved {
        task: task.clone(),
        from: held.agent.clone(),
        to: Agent {
            kind: known.kind.to_owned(),
            model: Some(model.id),
        },
        handover: moves::handover(&run, &task, &from, &files),
        from_name: from,
        to_name: known.short.to_owned(),
        at: now_ms(),
        until,
        files: u32::try_from(files.len()).unwrap_or(u32::MAX),
        full: app.limit_switch.access.get(&key) == Some(&true),
    };
    orchestrator::move_task(app, &id, moved)
}

/// A move that was given up is not settled, so it is tried or offered again.
fn not_moved(app: &mut App, run: String, task: String, why: &str) -> Task<Msg> {
    app.limit_switch.settled.remove(&Subject::Task(run, task));
    app.status = format!("The task was not moved: {why}");
    Task::none()
}

/// The person agreed: a task moves, or a session is handed to the next agent.
fn go_on(app: &mut App, subject: Subject) -> Task<Msg> {
    let Some(at) = app
        .limit_switch
        .offers
        .iter()
        .position(|o| o.subject == subject)
    else {
        return Task::none();
    };
    let (to, until) = (
        app.limit_switch.offers[at].to,
        app.limit_switch.offers[at].until,
    );
    let session = match &subject {
        Subject::Task(run, task) => app.orchestrator.session_of(run, Some(task)),
        Subject::Session(session) => Some(*session),
    };
    let Some(session) = session.filter(|s| pane_of(app, *s).is_some()) else {
        app.limit_switch.offers.remove(at);
        return Task::none();
    };
    if !may_move(facts(app, session)) {
        app.status = "Answer its question, or send what you typed there, first.".into();
        return Task::none();
    }
    let known = &KNOWN[to];
    let Some(model) = model_of(app, known).filter(|_| has_room(app, known)) else {
        app.status = format!("{} has no room now.", known.short);
        return Task::none();
    };
    app.limit_switch.offers.remove(at);
    if let Subject::Task(run, task) = &subject {
        if app.orchestrator.waits_on_question(run, task) {
            app.limit_switch.settled.remove(&subject);
            app.status =
                "The task has a question waiting. Answer it, and the switch is offered again."
                    .into();
            return Task::none();
        }
    }
    match subject {
        Subject::Task(run, task) => {
            let Some(run) = app.orchestrator.run(&run).cloned() else {
                return Task::none();
            };
            look(app, &run, &task, until, to, true)
        }
        Subject::Session(session) => hand_on(app, session, until, model),
    }
}

/// The old session stays as it is; the chat gets another agent, which never starts with full access.
fn hand_on(app: &mut App, session: SessionId, until: i64, model: Model) -> Task<Msg> {
    let Some(index) = app.panes.iter().position(|p| p.snapshot.session == session) else {
        return Task::none();
    };
    app.focused = index;
    app.panes[index].handed = true;
    let reset = app.limit_switch.stopped.get(&session).copied();
    carry_on::done_with(app, session, reset.unwrap_or(until));
    let shown = super::chat::open(app);
    let handed = super::chat_switch::hand_on(app, session, model, GO_ON);
    Task::batch([shown, handed])
}

/// A session the person started stopped at a limit: offers the next agent, once for that limit.
fn offer_session(app: &mut App, session: SessionId, now: i64) {
    let subject = Subject::Session(session);
    let state = &app.limit_switch;
    let dealt = state
        .settled
        .get(&subject)
        .is_some_and(|until| *until > now);
    if dealt || app.orchestrator.run_of(session).is_some() {
        return;
    }
    let Some(until) = limit_until(app, session, now) else {
        return;
    };
    let Some(pane) = pane_of(app, session) else {
        return;
    };
    let Some(kind) = pane.kind.agent().filter(|_| !pane.ended()) else {
        return;
    };
    if !may_move(facts(app, session)) {
        return;
    }
    let status = pane
        .agent_session
        .as_ref()
        .and_then(|id| app.live.statuses.get(id));
    let from = Agent {
        kind: if pane.local { "local" } else { kind }.to_owned(),
        model: status.and_then(|s| s.model_id.clone().or_else(|| s.model_name.clone())),
    };
    let name = words::cut(&app.shown_name(pane), words::NAME_SHOWN);
    let Some(to) = pick(app, false, &from) else {
        return;
    };
    let body = format!(
        "{name} is waiting. {} {} can go on from its notes.",
        back(app, session, &short_of(&from)),
        to.short
    );
    let asked = offer(subject.clone(), until, &from, to, body);
    app.limit_switch.settled.insert(subject, until);
    app.limit_switch.offers.push(asked);
}

/// Whether an offer still stands: its limit is the one it was made for and nothing moved on.
fn stands(app: &App, offer: &Offer, now: i64) -> bool {
    match &offer.subject {
        Subject::Task(run, task) => app
            .orchestrator
            .run(run)
            .filter(|run| run.is_open())
            .and_then(|run| run.task(task))
            .is_some_and(|t| {
                t.state
                    == TaskState::Limited {
                        until: Some(offer.until),
                    }
            }),
        Subject::Session(session) => {
            limit_until(app, *session, now).is_some()
                && pane_of(app, *session)
                    .is_some_and(|p| !p.ended() && p.activity != Some(RuleState::Working))
        }
    }
}

pub(super) fn tick(app: &mut App, now: Instant) -> Task<Msg> {
    let early = app
        .limit_switch
        .checked
        .is_some_and(|at| now.duration_since(at) < CHECK_EVERY);
    if early {
        return Task::none();
    }
    app.limit_switch.checked = Some(now);
    let clock = now_ms();
    let mut offers = std::mem::take(&mut app.limit_switch.offers);
    // An example's offer is of no real run, so it is left alone.
    if app.orch.example.is_empty() {
        offers.retain(|offer| stands(app, offer, clock));
    }
    app.limit_switch.offers = offers;
    let open: HashSet<SessionId> = app.panes.iter().map(|p| p.snapshot.session).collect();
    app.limit_switch
        .stopped
        .retain(|session, _| open.contains(session));
    let limited: Vec<SessionId> = open
        .into_iter()
        .filter(|session| limit_until(app, *session, clock).is_some())
        .collect();
    if limited.is_empty() {
        return Task::none();
    }
    if app.models.catalog.is_none() {
        return super::chat_box::read_models(app);
    }
    for session in limited {
        offer_session(app, session, clock);
    }
    Task::none()
}

/// Closes what Escape may close. None when nothing of it is open.
pub(super) fn dismiss(app: &App) -> Option<Msg> {
    if app.limit_switch.handover.is_some() {
        Some(msg(LimitSwitchMsg::Handover(None)))
    } else {
        app.limit_switch.dialog.then(|| msg(LimitSwitchMsg::Close))
    }
}

fn keep(app: &mut App, next: crate::limit_switch::LimitSwitch) {
    super::prefs::change_settings(app, |s| s.limit_switch = next.clone());
}

pub(super) fn update(app: &mut App, message: LimitSwitchMsg) -> Task<Msg> {
    let order = &app.settings.limit_switch;
    match message {
        LimitSwitchMsg::Open => {
            app.limit_switch.dialog = true;
            return super::chat_box::read_models(app);
        }
        LimitSwitchMsg::Close => app.limit_switch.dialog = false,
        LimitSwitchMsg::Shift(at, up) => {
            let next = order.shifted(at, up);
            keep(app, next);
        }
        LimitSwitchMsg::Turn(at, on) => {
            let next = order.switched(at, on);
            keep(app, next);
        }
        LimitSwitchMsg::How(how) => {
            let mut next = order.clone();
            next.how = how;
            keep(app, next);
        }
        LimitSwitchMsg::UseSuggestion => {
            if let Some(suggestion) = app.limit_switch.suggestion.take() {
                let next = app.settings.limit_switch.reordered(&suggestion.order);
                keep(app, next);
            }
        }
        LimitSwitchMsg::DismissSuggestion => app.limit_switch.suggestion = None,
        LimitSwitchMsg::Handover(shown) => app.limit_switch.handover = shown,
        LimitSwitchMsg::GoOn(subject) => return go_on(app, subject),
        // The limit stays settled, so it is not asked about again.
        LimitSwitchMsg::Wait(subject) => {
            app.limit_switch.offers.retain(|o| o.subject != subject);
        }
        LimitSwitchMsg::Looked(moving, files) => return looked(app, moving, files),
        LimitSwitchMsg::Example(kind) => return example::show(app, &kind),
    }
    Task::none()
}
