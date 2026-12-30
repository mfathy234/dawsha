//! Carries a session on after a usage limit: watches every agent pane, types one short message once the limit has
//! reset, and looks at the pane again before the text and before Enter.

use super::{pr_watch, App, Msg};
use crate::carry_on::{blocker, is_limit_menu, Armed, Facts, MESSAGE, TRIES_MAX};
use crate::carry_read::Stops;
use crate::chat_compose::{detect_terminal_menu, limit_of, read_ask, screen_tail, SCREEN_ROWS};
use crate::pane::Pane;
use crate::when_done::is_report;
use dawsha_core::ids::SessionId;
use dawsha_core::message::Message;
use dawsha_status::rules::RuleState;
use iced::Task;
use std::collections::{HashMap, HashSet};
use std::time::{Duration, Instant};

const READ_EVERY: Duration = Duration::from_secs(5);

#[derive(Debug, Clone)]
pub enum CarryOnMsg {
    Read(Stops),
    Cancel(SessionId),
    Submit(SessionId, u64),
}

#[derive(Debug, Default)]
pub struct CarryOnState {
    pub limits: crate::carry_on::CarryOn,
    seen: crate::carry_read::Seen,
    read_at: Option<Instant>,
    reading: bool,
    /// What the saved list says; None until it was read.
    saved: Option<HashMap<String, i64>>,
    /// Set while Dawsha's own keys go in, so they don't count as the person's.
    sending: bool,
}

fn msg(message: CarryOnMsg) -> Msg {
    Msg::CarryOn(message)
}

fn pane_of(app: &App, session: SessionId) -> Option<&Pane> {
    app.panes
        .iter()
        .find(|pane| pane.snapshot.session == session)
}

fn working(pane: &Pane) -> bool {
    pane.activity == Some(RuleState::Working)
}

pub(super) fn tick(app: &mut App, now: Instant) -> Task<Msg> {
    // A run carries its own sessions on, whatever the setting says for the others.
    let every = app.settings.more.carry_on_after_limit;
    if !every && !app.orchestrator.tonight_open() && !app.orchestrator.tasks_open() {
        app.carry_on.limits.clear();
        // The logs are still read, so a session stopped at a limit can be offered another agent.
        return read_due(app, now);
    }
    recall(app);
    let open: HashSet<SessionId> = app.panes.iter().map(|p| p.snapshot.session).collect();
    let shown = app.carry_on.limits.waiting().len();
    app.carry_on.limits.keep(&open);
    for (session, agent) in app.carry_on.limits.waiting() {
        let Some(pane) = pane_of(app, session) else {
            continue;
        };
        let left_out = !every && !app.orchestrator.carries(session);
        if left_out || pane.ended() || pane.agent_session.as_ref() != Some(&agent) {
            app.carry_on.limits.forget(session);
        } else if working(pane) {
            app.carry_on.limits.cancel(session);
        }
    }
    let now_ms = chrono::Utc::now().timestamp_millis();
    let mut tasks: Vec<Task<Msg>> = app
        .carry_on
        .limits
        .due(now_ms)
        .into_iter()
        .map(|session| fire(app, session))
        .collect();
    tasks.push(read_due(app, now));
    remember(app, now_ms);
    // A line that came or went changes the rows its terminal gets.
    if app.carry_on.limits.waiting().len() != shown {
        super::quiet::sync(app);
    }
    Task::batch(tasks)
}

/// This limit is dealt with for this session, whether or not a message waited for it.
pub(super) fn done_with(app: &mut App, session: SessionId, resets_at: i64) {
    let agent = pane_of(app, session).and_then(|pane| pane.agent_session.clone());
    let Some(agent) = agent else {
        return;
    };
    recall(app);
    app.carry_on.limits.done_with(session, &agent, resets_at);
    remember(app, chrono::Utc::now().timestamp_millis());
}

/// Takes in what was dealt with before the app last closed.
fn recall(app: &mut App) {
    if app.carry_on.saved.is_some() {
        return;
    }
    let folder = app.notification_folder.as_deref();
    let saved = folder.map(crate::carry_saved::load).unwrap_or_default();
    app.carry_on.limits.set_handled(saved.clone());
    app.carry_on.saved = Some(saved);
}

fn remember(app: &mut App, now_ms: i64) {
    if app.carry_on.saved.as_ref() == Some(app.carry_on.limits.handled()) {
        return;
    }
    let handled = app.carry_on.limits.handled().clone();
    if let Some(folder) = app.notification_folder.as_deref() {
        if let Err(error) = crate::carry_saved::save(folder, &handled, now_ms) {
            app.status = format!("Could not keep the cancelled limits: {error}");
        }
    }
    app.carry_on.saved = Some(handled);
}

fn read_due(app: &mut App, now: Instant) -> Task<Msg> {
    let early = app
        .carry_on
        .read_at
        .is_some_and(|at| now.duration_since(at) < READ_EVERY);
    let Some(homes) = app.locations.sessions.clone() else {
        return Task::none();
    };
    if early || app.carry_on.reading {
        return Task::none();
    }
    app.carry_on.read_at = Some(now);
    let asked: Vec<_> = app
        .panes
        .iter()
        .filter(|pane| !pane.ended() && !working(pane))
        .filter_map(|pane| Some((pane.snapshot.session, super::session::request_for(pane)?)))
        .collect();
    if asked.is_empty() {
        return Task::none();
    }
    app.carry_on.reading = true;
    let seen = app.carry_on.seen.clone();
    crate::work::perform(
        async move { crate::carry_read::read(&homes, asked, seen) },
        |read| msg(CarryOnMsg::Read(read)),
    )
}

pub(super) fn update(app: &mut App, message: CarryOnMsg) -> Task<Msg> {
    match message {
        CarryOnMsg::Read(read) => take_in(app, read, chrono::Utc::now().timestamp_millis()),
        CarryOnMsg::Cancel(session) => {
            app.carry_on.limits.cancel(session);
        }
        CarryOnMsg::Submit(session, ticket) => submit(app, session, ticket),
    }
    super::quiet::sync(app);
    Task::none()
}

/// Starts waiting for the sessions whose logs end at a limit with a reset still to come.
pub(super) fn take_in(app: &mut App, read: Stops, now_ms: i64) {
    app.carry_on.reading = false;
    app.carry_on.seen = read.seen;
    let every = app.settings.more.carry_on_after_limit;
    for (session, agent, stop) in read.sessions {
        super::limit_switch::seen(app, session, &agent, stop);
        if !every && !app.orchestrator.carries(session) {
            continue;
        }
        let Some(pane) = pane_of(app, session) else {
            continue;
        };
        let idle = !pane.ended() && !working(pane) && !super::chat::starting(pane);
        if !idle || pane.agent_session.as_ref() != Some(&agent) {
            continue;
        }
        let Some(stop) = stop else {
            app.carry_on.limits.forget(session);
            continue;
        };
        let status = app.live.statuses.get(&agent);
        let reset = stop
            .resets_at
            .or_else(|| limit_of(status, now_ms).and_then(|limit| limit.resets_at));
        let Some(reset) = reset else {
            continue;
        };
        let armed = app
            .carry_on
            .limits
            .arm(session, &agent, reset, stop.worked, now_ms);
        if armed == Armed::GaveUp {
            say(
                app,
                session,
                &format!("stopped carrying on after {TRIES_MAX} tries."),
            );
        }
    }
}

fn say(app: &mut App, session: SessionId, words: &str) {
    let name = pane_of(app, session).map_or("The session", |pane| pane.name.as_str());
    app.status = format!("{name}: {words}");
}

fn facts(app: &App, session: SessionId, agent: &str) -> Facts {
    let Some(pane) = pane_of(app, session) else {
        return Facts {
            ended: true,
            ..Facts::default()
        };
    };
    let tail = screen_tail(&pane.reading_lines(), SCREEN_ROWS);
    let asked_in_log = app
        .chat
        .of(session)
        .and_then(|chat| chat.compose.logged.as_ref())
        .is_some_and(|(of, _)| *of == session);
    Facts {
        same_agent: pane.agent_session.as_deref() == Some(agent),
        ended: pane.ended(),
        working: working(pane),
        approval: pr_watch::asks_now(pane) || pr_watch::asks_approval(pane),
        menu: asked_in_log
            || pr_watch::refusal_of(pane).is_some()
            || detect_terminal_menu(&tail)
            || read_ask(&tail).is_some(),
        away: pane.offset > 0 || pane.mine.snooze.is_some(),
        typed: false,
    }
}

pub(super) fn drafted(app: &App, session: SessionId) -> bool {
    app.pr_watch.typed.contains(&session)
        || app
            .chat
            .of(session)
            .is_some_and(|chat| !chat.draft.trim().is_empty())
}

/// A message the person queued goes by itself, and takes the place of this one.
fn queued(app: &App, session: SessionId) -> bool {
    app.chat
        .of(session)
        .is_some_and(|chat| chat.compose.pending.iter().any(|p| p.session == session))
}

/// Types the message of a session whose limit has reset.
pub(super) fn fire(app: &mut App, session: SessionId) -> Task<Msg> {
    let Some(agent) = app
        .carry_on
        .limits
        .waiting()
        .into_iter()
        .find_map(|(of, agent)| (of == session).then_some(agent))
    else {
        return Task::none();
    };
    if queued(app, session) {
        app.carry_on.limits.cancel(session);
        return Task::none();
    }
    let facts = Facts {
        typed: drafted(app, session),
        ..facts(app, session, &agent)
    };
    let only_menu = blocker(Facts {
        menu: false,
        ..facts
    })
    .is_none();
    if only_menu && limit_menu_shown(app, session) {
        let now_ms = chrono::Utc::now().timestamp_millis();
        if app.carry_on.limits.close_menu(session, now_ms) {
            press(app, session, b"\x1b");
            return Task::none();
        }
    }
    if let Some(why) = blocker(facts) {
        app.carry_on.limits.cancel(session);
        say(app, session, &format!("did not continue, {why}."));
        return Task::none();
    }
    let Some(kind) = pane_of(app, session).map(|pane| pane.kind) else {
        return Task::none();
    };
    app.carry_on.sending = true;
    let typed = super::chat::type_message(app, session, MESSAGE);
    app.carry_on.sending = false;
    let Some(ticket) = typed.and_then(|_| app.carry_on.limits.typed(session)) else {
        return Task::none();
    };
    if app.chat.of(session).is_some() {
        let before = app.chat.selected();
        app.chat.select(Some(session));
        super::chat_sent::note(app, session, MESSAGE);
        app.chat.select(before);
    }
    let delay = super::chat::submit_delay_of(kind);
    let enter = crate::work::perform(async move { std::thread::sleep(delay) }, move |()| {
        msg(CarryOnMsg::Submit(session, ticket))
    });
    super::turns::snapshot_then(app, session, MESSAGE, enter)
}

fn submit(app: &mut App, session: SessionId, ticket: u64) {
    let Some(agent) = app.carry_on.limits.take_typed(session, ticket) else {
        return;
    };
    if let Some(why) = blocker(facts(app, session, &agent)) {
        say(app, session, &format!("did not press Enter, {why}."));
        return;
    }
    press(app, session, crate::chat::SUBMIT);
}

fn press(app: &mut App, session: SessionId, keys: &[u8]) {
    app.carry_on.sending = true;
    app.send(Message::Input {
        session,
        bytes: keys.to_vec(),
    });
    app.carry_on.sending = false;
}

fn limit_menu_shown(app: &App, session: SessionId) -> bool {
    pane_of(app, session)
        .filter(|pane| pane.kind == crate::pane::Kind::Claude)
        .is_some_and(|pane| is_limit_menu(&screen_tail(&pane.reading_lines(), SCREEN_ROWS)))
}

/// Holds the PC awake while an agent works, waits for what it left running, or is about to carry on.
pub(super) fn keep_awake(app: &mut App, now: Instant) {
    let busy = app.panes.iter().any(|pane| !pane.ended() && working(pane))
        || app
            .carry_on
            .limits
            .soon(chrono::Utc::now().timestamp_millis())
        || app.orchestrator.busy();
    let panes = &app.panes;
    let background = || {
        panes.iter().any(|pane| {
            pane.kind == crate::pane::Kind::Claude
                && !pane.ended()
                && crate::awake::left_running(&crate::pane::status_tail(pane.live_lines()))
        })
    };
    app.awake
        .tick(app.settings.more.keep_awake, busy, background, now);
}

/// Anything typed into a session that was not Dawsha carrying it on.
pub(super) fn person_typed(app: &mut App, session: SessionId, bytes: &[u8]) {
    if app.carry_on.sending || is_report(bytes) {
        return;
    }
    let agent = app
        .panes
        .iter()
        .find(|pane| pane.snapshot.session == session)
        .and_then(|pane| pane.agent_session.as_deref());
    if app.carry_on.limits.person_typed(session, agent) {
        say(app, session, "did not press Enter, you typed in it.");
    }
}

/// Another account has its own limits, so nothing keeps waiting for the old one's.
pub(super) fn account_switched(app: &mut App) {
    for pane in &app.panes {
        if pane.kind != crate::pane::Kind::Claude || pane.account.is_some() {
            continue;
        }
        app.carry_on.limits.cancel(pane.snapshot.session);
    }
    super::quiet::sync(app);
}
