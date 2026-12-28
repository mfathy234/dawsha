//! The window's side of "While you were away": it follows the sessions from leaving to coming back, keeps the card in
//! the settings and carries out its buttons. A question is answered only while the session still shows it.

use super::prefs::change_settings;
use super::{update, App, Layout, Msg};
use crate::away_card::{
    ask, keep, project_name, Answered, Ask, Card, Column, Event, Seen, SeenState, Target, Watch,
};
use crate::home_needs::{needs_ask, QuickReply};
use crate::home_peek::reading_tail;
use crate::pane::{status_tail, Kind, Pane, STATUS_TAIL_ROWS};
use crate::pip_life::{Note, NoteKind, PipAct, PipEvent, RECAP_FOR};
use crate::services::now_millis;
use dawsha_core::ids::SessionId;
use dawsha_orchestrator::model::{RunState, TaskState};
use iced::widget::text_editor;
use iced::Task;
use std::time::Instant;

#[derive(Debug, Clone)]
pub enum AwayMsg {
    /// The reply, and the screen the card showed when it was pressed.
    Answer(u64, String, QuickReply),
    Open(Target),
    PlanFix,
    GotIt,
}

/// A question as the card shows it.
pub struct Question {
    pub screen: String,
    pub ask: Ask,
}

pub struct NeedRow {
    pub name: String,
    pub kind: Kind,
    pub waited: i64,
    pub target: Target,
    pub answered: Option<Answered>,
    pub question: Option<Question>,
    /// What a run asks, in its own words; empty for a session.
    pub words: String,
}

pub struct Row {
    pub title: String,
    pub about: String,
    pub target: Target,
}

/// The card as it stands now.
pub struct Shown {
    pub needs: Vec<NeedRow>,
    pub wrong: Vec<Row>,
    pub done: Vec<Row>,
}

impl Shown {
    pub fn is_empty(&self) -> bool {
        self.needs.is_empty() && self.wrong.is_empty() && self.done.is_empty()
    }

    pub fn waiting(&self) -> usize {
        self.needs
            .iter()
            .filter(|row| row.answered.is_none())
            .count()
    }
}

fn project_of(app: &App, session: SessionId) -> String {
    super::notebook_links::pane_project(app, session).unwrap_or_default()
}

fn state_of(pane: &Pane) -> SeenState {
    use crate::frame::model::State;
    match crate::app::sidebar::pane_state(pane) {
        State::Exited => SeenState::Ended(pane.exit.flatten().unwrap_or_default()),
        State::Needs => SeenState::Needs,
        State::Working => SeenState::Working,
        _ => SeenState::Idle,
    }
}

fn seen(app: &App) -> Vec<Seen> {
    app.panes
        .iter()
        .filter(|pane| pane.kind.agent().is_some() && pane.mine.snooze.is_none())
        .map(|pane| Seen {
            session: pane.snapshot.session.0,
            name: pane.name.clone(),
            project: project_of(app, pane.snapshot.session),
            state: state_of(pane),
        })
        .collect()
}

fn failed_tasks(app: &App) -> impl Iterator<Item = ((String, String), String, String)> + '_ {
    app.orch_runs().iter().flat_map(|run| {
        run.tasks
            .iter()
            .filter(|task| task.state == TaskState::Failed)
            .map(|task| {
                let key = (run.id.clone(), task.id.clone());
                (key, task.title.clone(), run.project.clone())
            })
    })
}

/// The person left.
pub(super) fn left(app: &mut App) {
    let mut watch = Watch::start(&seen(app));
    watch.failed_tasks = failed_tasks(app).map(|(key, ..)| key).collect();
    app.away_watch = Some(watch);
}

/// Looks at the sessions again while the person is away.
pub(super) fn sample(app: &mut App) {
    if app.away_watch.is_none() {
        return;
    }
    let now = now_millis();
    let seen = seen(app);
    let failed: Vec<_> = failed_tasks(app).collect();
    let Some(watch) = app.away_watch.as_mut() else {
        return;
    };
    watch.sample(now, &seen);
    for (key, title, project) in failed {
        let target = Target::Run(key.0.clone());
        if watch.failed_tasks.insert(key) {
            let name = format!("{title} failed");
            let event = Event::new(now, Column::Wrong, target, &name, &project);
            keep(&mut watch.events, event.detail("at the checks"));
        }
    }
}

/// What the Orchestrator's runs finished or asked, each with its own time.
fn run_events(app: &App) -> Vec<Event> {
    let mut events = Vec::new();
    for run in app.orch_runs() {
        let event = |at, column, name: &str| {
            Event::new(at, column, Target::Run(run.id.clone()), name, &run.project)
        };
        if let (RunState::Done, Some(ended)) = (run.state, run.ended) {
            events.push(event(ended, Column::Done, &run.goal));
        }
        if let Some(question) = run.asks_person().filter(|_| run.is_open()) {
            events.push(event(question.asked, Column::Needs, &run.goal).detail(&question.text));
        }
    }
    events
}

/// The person is back after `away_ms`. A short absence leaves the card as it was.
pub(super) fn returned(app: &mut App, away_ms: u64) {
    sample(app);
    let Some(watch) = app.away_watch.take() else {
        return;
    };
    if away_ms < dawsha_system::away::AWAY_MIN_MS {
        return;
    }
    let until = now_millis();
    let from = until.saturating_sub(i64::try_from(away_ms).unwrap_or(i64::MAX));
    let mut happened = watch.events;
    happened.extend(run_events(app));
    let Some(card) = Card::build(from, until, watch.worked.len(), happened) else {
        return;
    };
    change_settings(app, |settings| settings.away_card = Some(card));
    point(app);
}

/// The companion says the card is there.
fn point(app: &mut App) {
    let pip = &app.settings.pip;
    let quiet = pip.quiet_at(crate::companion_prefs::minute_of_day());
    let on_home = app.settings.home_layout.has("away");
    if !app.settings.companion || !pip.recap || quiet || !on_home || shown(app).is_empty() {
        return;
    }
    let note = Note {
        kind: NoteKind::Recap,
        title: Some("Welcome back!".to_string()),
        sessions: Vec::new(),
        lines: vec!["Home has what happened while you were away.".to_string()],
        actions: vec![
            ("Show".to_string(), PipAct::Home),
            ("Dismiss".to_string(), PipAct::Dismiss),
        ],
        until: Some(Instant::now() + RECAP_FOR),
    };
    if app.pip_life.say(note) {
        app.companion.hop();
    }
}

/// A question whose session works again or ended is gone, so a later one is not shown in its place.
pub(super) fn sweep(app: &mut App) {
    let Some(card) = &app.settings.away_card else {
        return;
    };
    let gone: Vec<usize> = card
        .events
        .iter()
        .enumerate()
        .filter(|(_, event)| {
            event.column == Column::Needs && !event.over && event.answered.is_none()
        })
        .filter(|(_, event)| {
            let Target::Session(id) = event.target else {
                return false;
            };
            app.panes.iter().any(|pane| {
                pane.snapshot.session.0 == id
                    && matches!(state_of(pane), SeenState::Working | SeenState::Ended(_))
            })
        })
        .map(|(at, _)| at)
        .collect();
    if gone.is_empty() {
        return;
    }
    change_settings(app, |settings| {
        if let Some(card) = settings.away_card.as_mut() {
            for at in gone {
                card.events[at].over = true;
            }
        }
    });
}

fn pane_at(app: &App, session: u64) -> Option<usize> {
    app.panes
        .iter()
        .position(|pane| pane.snapshot.session.0 == session)
}

fn question_of(pane: &Pane) -> Question {
    let tail = status_tail(&reading_tail(pane, STATUS_TAIL_ROWS));
    Question {
        screen: crate::inbox_page::question(&tail).screen,
        ask: ask(&tail),
    }
}

fn need_row(app: &App, event: &Event, now: i64) -> Option<NeedRow> {
    let mut row = NeedRow {
        name: event.name.clone(),
        kind: Kind::Claude,
        waited: now.saturating_sub(event.at),
        target: event.target.clone(),
        answered: event.answered,
        question: None,
        words: event.detail.clone(),
    };
    match &event.target {
        Target::Session(id) => {
            let pane = &app.panes[pane_at(app, *id)?];
            if project_of(app, pane.snapshot.session) != event.project {
                return None;
            }
            row.kind = pane.kind;
            row.name.clone_from(&pane.name);
            if event.answered.is_none() {
                let waits =
                    !event.over && pane.mine.snooze.is_none() && state_of(pane) == SeenState::Needs;
                row.question = waits.then(|| question_of(pane));
                row.question.as_ref()?;
            }
        }
        Target::Run(id) => {
            let run = app.orch_run(id).filter(|run| run.is_open())?;
            run.asks_person()
                .filter(|question| question.asked == event.at)?;
        }
        _ => return None,
    }
    Some(row)
}

pub fn shown(app: &App) -> Shown {
    let mut shown = Shown {
        needs: Vec::new(),
        wrong: Vec::new(),
        done: Vec::new(),
    };
    let Some(card) = &app.settings.away_card else {
        return shown;
    };
    let now = now_millis();
    for event in &card.events {
        let row = |title: String| Row {
            title,
            about: event.about(),
            target: event.target.clone(),
        };
        match event.column {
            Column::Needs => shown.needs.extend(need_row(app, event, now)),
            Column::Wrong => shown.wrong.push(row(event.name.clone())),
            Column::Done => shown.done.push(row(event.name.clone())),
        }
    }
    shown
}

/// The words of a question for a reader that must not see the command.
pub fn asks_in_words(app: &App, target: &Target) -> String {
    let tool = match target {
        Target::Session(id) => pane_at(app, *id)
            .and_then(|at| {
                needs_ask(&status_tail(&reading_tail(
                    &app.panes[at],
                    STATUS_TAIL_ROWS,
                )))
            })
            .filter(|words| words.starts_with("Run "))
            .map(|_| "Asks to run a command."),
        _ => None,
    };
    tool.unwrap_or("Waits for an answer.").to_string()
}

fn open(app: &mut App, target: &Target) -> Task<Msg> {
    match target {
        Target::Session(id) => match pane_at(app, *id) {
            Some(at) => super::home::home_open(app, at),
            None => {
                app.status = "That session is closed.".to_string();
                Task::none()
            }
        },
        Target::Run(id) => update(app, Msg::OrchUi(crate::orch::OrchUiMsg::Open(id.clone()))),
        Target::Missions => update(app, Msg::SetLayout(Layout::Missions)),
        Target::Work => update(app, Msg::SetLayout(Layout::Delivery)),
        Target::Nowhere => Task::none(),
    }
}

/// Answers through the Inbox's path, after looking that the session still shows the question the card showed.
fn answer(app: &mut App, session: u64, screen: String, reply: QuickReply) -> Task<Msg> {
    let still = pane_at(app, session).is_some_and(|at| {
        let pane = &app.panes[at];
        if state_of(pane) != SeenState::Needs {
            return false;
        }
        let now = question_of(pane);
        now.screen == screen && now.ask.replies.contains(&reply)
    });
    // The Inbox types nothing into a screen it has answered, so the card must not say it did.
    let asked = Some((session, screen.clone()));
    if !still || app.pages.inbox.answered == asked {
        return open(app, &Target::Session(session));
    }
    let answered = match reply {
        QuickReply::Allow => Answered::Allowed,
        QuickReply::Deny => Answered::Denied,
        QuickReply::Choice { .. } => Answered::Chosen,
    };
    let sent = update(
        app,
        Msg::Page(super::pages::PageMsg::Inbox(
            super::pages::InboxMsg::Answer(session, screen, reply),
        )),
    );
    let took = app
        .pages
        .inbox
        .answered
        .as_ref()
        .is_some_and(|(to, _)| *to == session);
    if !took {
        return sent;
    }
    change_settings(app, |settings| {
        let events = settings.away_card.iter_mut().flat_map(|c| &mut c.events);
        for event in events {
            if event.column == Column::Needs && event.target == Target::Session(session) {
                event.answered = Some(answered);
            }
        }
    });
    sent
}

/// The prompt that asks for a fix of everything that went wrong.
fn fix_prompt(wrong: &[Row]) -> String {
    let mut words = "This went wrong while I was away. Find out why and plan a fix. Change nothing until I agree.\n"
        .to_string();
    for row in wrong {
        words.push_str(&format!("\n- {} ({})", row.title, row.about));
    }
    words
}

/// Opens the New chat dialog with the failures written in it. The person sends it.
fn plan_fix(app: &mut App) -> Task<Msg> {
    use super::start_chat::ChatMsg;
    use super::start_flow::StartMsg;
    let wrong = shown(app).wrong;
    if wrong.is_empty() {
        return Task::none();
    }
    let folder = app
        .settings
        .away_card
        .iter()
        .flat_map(|card| &card.events)
        .find(|event| event.column == Column::Wrong && !project_name(&event.project).is_empty())
        .map(|event| event.project.clone());
    let project = super::sidebar::projects(app)
        .into_iter()
        .find(|project| Some(&project.folder) == folder.as_ref())
        .map(|project| project.id);
    let chat = |message| Msg::StartUi(StartMsg::Chat(message));
    let mut tasks = vec![update(app, chat(ChatMsg::Open))];
    if let Some(project) = project {
        tasks.push(update(app, chat(ChatMsg::Project(project))));
    }
    if let Some(dialog) = app.start.chat.as_mut() {
        dialog.prompt = text_editor::Content::with_text(&fix_prompt(&wrong));
    }
    Task::batch(tasks)
}

pub(super) fn handle(app: &mut App, message: AwayMsg) -> Task<Msg> {
    match message {
        AwayMsg::Answer(session, screen, reply) => return answer(app, session, screen, reply),
        AwayMsg::Open(target) => return open(app, &target),
        AwayMsg::PlanFix => return plan_fix(app),
        AwayMsg::GotIt => change_settings(app, |settings| settings.away_card = None),
    }
    Task::none()
}

fn add(app: &mut App, event: Event) {
    if let Some(watch) = app.away_watch.as_mut() {
        keep(&mut watch.events, event);
    }
}

/// A merge, a finished mission or a handover, as the companion hears of it.
pub(super) fn heard(app: &mut App, event: &PipEvent) {
    if app.away_watch.is_none() {
        return;
    }
    let (name, target) = match event {
        PipEvent::Merged { number: Some(n) } => {
            (format!("Pull request {n} was merged"), Target::Work)
        }
        PipEvent::Mission { name } => (format!("Mission {name} finished"), Target::Missions),
        PipEvent::Handover { name, to } => {
            let target = app
                .panes
                .iter()
                .find(|pane| pane.name == *name)
                .map_or(Target::Nowhere, |pane| {
                    Target::Session(pane.snapshot.session.0)
                });
            (format!("{name} was handed over to {to}"), target)
        }
        _ => return,
    };
    let project = match target {
        Target::Session(id) => project_of(app, SessionId(id)),
        _ => String::new(),
    };
    add(
        app,
        Event::new(now_millis(), Column::Done, target, &name, &project),
    );
}

/// A watched pull request became ready, or its checks failed.
pub(super) fn pull_changed(
    app: &mut App,
    key: &str,
    state: Option<&dawsha_devops::watch::WatchState>,
) {
    let (Some(state), Some(before), Ok(id)) =
        (state, app.pr_watch.states.get(key), key.parse::<u64>())
    else {
        return;
    };
    if before.phase == state.phase {
        return;
    }
    let (column, name) = match state.phase.as_str() {
        "ready" => (
            Column::Done,
            format!("{}, pull request {} is ready", state.title, state.number),
        ),
        "failed" => (
            Column::Wrong,
            format!("Checks failed on pull request {}", state.number),
        ),
        _ => return,
    };
    let project = project_of(app, SessionId(id));
    let event = Event::new(now_millis(), column, Target::Session(id), &name, &project);
    add(app, event);
}

/// A session's picked checks finished with `failed` as the first one that did not pass.
pub(super) fn check_failed(app: &mut App, session: SessionId, failed: &str) {
    session_failed(app, session, "checks failed", &format!("at {failed}"));
}

/// A tests or build command in a terminal ended. The command itself is not kept.
pub(super) fn command_ended(app: &mut App, session: SessionId, command: &str, exit_code: i32) {
    if exit_code == 0 {
        return;
    }
    let what = if crate::gesture::is_test_run(command) {
        "tests failed"
    } else if command.split_whitespace().any(|word| word == "build") {
        "build failed"
    } else {
        return;
    };
    session_failed(app, session, what, "");
}

fn session_failed(app: &mut App, session: SessionId, what: &str, detail: &str) {
    if app.away_watch.is_none() {
        return;
    }
    let Some(at) = pane_at(app, session.0) else {
        return;
    };
    let name = format!("{}: {what}", app.panes[at].name);
    let project = project_of(app, session);
    let target = Target::Session(session.0);
    let event = Event::new(now_millis(), Column::Wrong, target, &name, &project);
    add(app, event.detail(detail));
}
