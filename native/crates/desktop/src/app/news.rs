//! Keeps the companion's news in step with what the app knows: the helpers of the sessions, sessions that finish
//! or wait, the Orchestrator's tasks and runs, and checks that fail. Everything is said through [`tell`].

use super::chat_reader::ChatReader;
use super::companion::count;
use super::prefs::change_settings;
use super::{update, App, Layout, Msg};
use crate::gesture::Gesture;
use crate::mini::Pill;
use crate::news::{Board, Kind, News, Open, Place, Show};
use crate::pane::status_tail;
use crate::pip_life::{NoteKind, PipAct, Sound};
use crate::pip_stats::Stat;
use dawsha_agents::worker_logs::WorkerState;
use dawsha_agents::workers::AgentKind;
use dawsha_core::ids::SessionId;
use dawsha_models::Maker;
use dawsha_orchestrator::{Run, RunState, Task as Step, TaskState};
use dawsha_sessions::SessionHomes;
use iced::Task;
use std::collections::{HashMap, HashSet};
use std::sync::{Arc, Mutex};
use std::time::{Duration, Instant};

/// How often the helpers' logs are read while something works, and while nothing does.
const READ_BUSY: Duration = Duration::from_secs(4);
const READ_QUIET: Duration = Duration::from_secs(20);
const SESSIONS_MAX: usize = 16;
/// A session that rests less than this goes on with the same job.
const SAME_JOB_MS: i64 = 10_000;
/// How long a finished worker stays in the list.
const LISTED_MS: i64 = 10 * 60 * 1000;
const ROWS_MAX: usize = 8;

/// A helper as its log last showed it.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Found {
    id: String,
    maker: Maker,
    name: String,
    state: WorkerState,
    started_ms: i64,
    ended_ms: i64,
}

/// One session's helpers; None when they could not be read.
pub type Read = (u64, Option<Vec<Found>>);

/// A row of the list behind the count.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Row {
    pub session: Option<u64>,
    pub maker: Maker,
    pub name: String,
    pub about: String,
    pub running: bool,
}

/// What the pill shows.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Face {
    /// How many workers run.
    Count(usize),
    /// The workers, and how many more there are.
    List(Vec<Row>, usize),
    Pill(Vec<News>),
}

/// When a session began to work, and when it last stopped.
#[derive(Debug, Clone, Copy)]
struct Span {
    started_ms: i64,
    stopped_ms: Option<i64>,
}

#[derive(Debug)]
struct Seen {
    state: RunState,
    steps: HashMap<String, bool>,
}

#[derive(Debug, Default)]
pub struct State {
    board: Board,
    /// What is on screen, and what has just left it.
    pub(crate) face: Option<Face>,
    pub(crate) gone: Option<(Face, Instant)>,
    hovered: bool,
    list: bool,
    spans: HashMap<u64, Span>,
    helpers: HashMap<u64, Vec<Found>>,
    runs: HashMap<String, Seen>,
    reader: Arc<Mutex<ChatReader>>,
    reading: bool,
    read_at: Option<Instant>,
}

#[derive(Debug, Clone)]
pub enum NewsMsg {
    Read(Vec<Read>),
    Hover(bool),
    List(bool),
    /// A button or a row was pressed.
    Press(Open, String),
    Show(Show),
    Place(Place),
}

fn now_ms() -> i64 {
    crate::services::now_millis()
}

fn minutes(from_ms: i64, to_ms: i64) -> String {
    match (to_ms - from_ms) / 60_000 {
        ..1 => "under 1 min".to_string(),
        whole => format!("{whole} min"),
    }
}

fn maker_name(maker: Maker) -> &'static str {
    match maker {
        Maker::Claude => "Claude",
        Maker::Codex => "Codex",
        Maker::Antigravity => "Antigravity",
        Maker::Local => "Local model",
    }
}

fn maker_of_kind(kind: &str) -> Maker {
    match kind {
        "codex" => Maker::Codex,
        "agy" => Maker::Antigravity,
        "local" => Maker::Local,
        _ => Maker::Claude,
    }
}

/// Quiet hours, or a companion that does not celebrate: no finishes and no moves.
fn muted(app: &App) -> bool {
    !app.settings.pip.celebrates
        || app
            .settings
            .pip
            .quiet_at(crate::companion_prefs::minute_of_day())
}

fn with_companion(app: &App) -> bool {
    app.settings.companion && app.settings.news.place == Place::Companion
}

/// The one way news is told, for every feature.
pub(super) fn tell(app: &mut App, news: News) {
    let now = Instant::now();
    let (kind, muted) = (news.kind, muted(app));
    if !app
        .news
        .board
        .tell(news, app.settings.news.show, muted, now)
    {
        return;
    }
    if with_companion(app) && !muted {
        cheer(app, kind);
    }
    refresh(app, now);
}

/// The companion's own move for this news.
fn cheer(app: &mut App, kind: Kind) {
    app.pip_ui.napping = false;
    match kind {
        Kind::Done => {
            app.companion.hop();
            super::pip_play::pleased(app);
        }
        Kind::Job | Kind::Release => {
            super::pip_play::start(app, Gesture::Party);
            super::pip_life::burst(app, 4, true);
            count(app, Stat::Cheer);
            super::pip_life::play(app, Sound::Done);
        }
        Kind::Ask => super::pip_play::start(app, Gesture::Wave),
        Kind::Failed => super::pip_play::start(app, Gesture::Worry),
    }
}

pub(super) fn tick(app: &mut App, now: Instant) -> Task<Msg> {
    spans(app);
    questions(app);
    orchestrator(app);
    let held = with_companion(app) && speaking(app);
    app.news.board.rest(now, app.news.hovered, held);
    refresh(app, now);
    read(app, now)
}

/// The companion has something of its own open over him.
fn speaking(app: &App) -> bool {
    app.pip_life.note.is_some() || app.pip_ui.menu.is_some() || app.pip_ui.intro.is_some()
}

fn spans(app: &mut App) {
    let now = now_ms();
    for pane in &app.panes {
        let session = pane.snapshot.session.0;
        if crate::mini::pill_for(pane) == Pill::Working {
            let span = app.news.spans.entry(session).or_insert(Span {
                started_ms: now,
                stopped_ms: None,
            });
            if span.stopped_ms.is_some_and(|at| now - at > SAME_JOB_MS) {
                span.started_ms = now;
            }
            span.stopped_ms = None;
        } else if let Some(span) = app.news.spans.get_mut(&session) {
            span.stopped_ms.get_or_insert(now);
        }
    }
}

/// Sessions that finished out of the person's sight. One that ran several workers finished a job.
pub(super) fn finished(app: &mut App, sessions: &[SessionId]) {
    let now = now_ms();
    for session in sessions {
        let Some(pane) = app.panes.iter().find(|p| p.snapshot.session == *session) else {
            continue;
        };
        let Some(agent) = pane.kind.agent() else {
            continue;
        };
        let session = session.0;
        let span = app.news.spans.get(&session).copied().unwrap_or(Span {
            started_ms: now,
            stopped_ms: None,
        });
        let end = span.stopped_ms.unwrap_or(now);
        let workers = app.news.helpers.get(&session).map_or(0, |found| {
            found
                .iter()
                .filter(|each| each.started_ms >= span.started_ms - SAME_JOB_MS)
                .count()
        });
        let took = minutes(span.started_ms, end);
        let news = if workers > 1 {
            News::new(
                Kind::Job,
                format!("session:{session}:{}", span.started_ms),
                &pane.name,
            )
            .line(&format!("{workers} workers in {took}"))
        } else {
            let maker = maker_of_kind(agent);
            News::new(Kind::Done, format!("session:{session}:{end}"), &pane.name)
                .line(&format!("{}, {took}", maker_name(maker)))
                .by(maker)
        };
        tell(app, news.opens(Open::Session(session)));
    }
}

/// The checks after a reply failed.
pub(super) fn checks_failed(app: &mut App, session: SessionId, failed: usize) {
    if failed == 0 || app.chat_on_screen(session) {
        return;
    }
    let Some(pane) = app.panes.iter().find(|p| p.snapshot.session == session) else {
        return;
    };
    let checks = if failed == 1 { "check" } else { "checks" };
    let news = News::new(
        Kind::Failed,
        format!("checks:{}:{}", session.0, now_ms()),
        &pane.name,
    )
    .line(&format!("{failed} {checks} did not pass"))
    .opens(Open::Session(session.0));
    tell(app, news);
}

fn session_key(session: u64) -> String {
    format!("ask:{session}")
}

fn run_key(run: &str) -> String {
    format!("ask-run:{run}")
}

/// The sessions and runs that wait for the person.
fn questions(app: &mut App) {
    let mut waiting = HashSet::new();
    let mut new = Vec::new();
    for (session, (_, name)) in &app.pip_life.need_since {
        let key = session_key(*session);
        if !app.news.board.knows(&key) {
            let asked = app
                .panes
                .iter()
                .find(|p| p.snapshot.session.0 == *session)
                .map(|p| crate::home_needs::card_ask(&status_tail(&p.reading_lines())))
                .unwrap_or_default();
            let news = News::new(Kind::Ask, key.clone(), name)
                .line(&asked)
                .opens(Open::Session(*session));
            new.push(news);
        }
        waiting.insert(key);
    }
    for (run, question) in app.orch_asks() {
        let key = run_key(&run.id);
        let news = News::new(Kind::Ask, key.clone(), "The Orchestrator")
            .line(question)
            .opens(Open::Run(run.id.clone()));
        new.push(news);
        waiting.insert(key);
    }
    app.news.board.answered(|key| waiting.contains(key));
    for news in new {
        if !app.news.board.knows(&news.key) {
            tell(app, news);
        }
    }
}

fn step_news(run: &Run, step: &Step, done: bool) -> News {
    let maker = maker_of_kind(&step.agent.kind);
    let key = format!("task:{}:{}:{}", run.id, step.id, step.attempts);
    let line = match (done, step.started, step.ended) {
        (false, ..) => "Its checks did not pass".to_string(),
        (true, Some(from), Some(to)) => {
            format!("{}, {}", maker_name(maker), minutes(from, to))
        }
        _ => maker_name(maker).to_string(),
    };
    let kind = if done { Kind::Done } else { Kind::Failed };
    News::new(kind, key, &step.title)
        .line(&line)
        .by(maker)
        .worker()
        .opens(Open::Run(run.id.clone()))
}

fn run_news(run: &Run) -> News {
    let workers = run.tasks.len();
    let mut line = format!("{workers} workers");
    if let (Some(from), Some(to)) = (run.started, run.ended) {
        line = format!("{line} in {}", minutes(from, to));
    }
    let mut checks = run.tasks.iter().flat_map(|task| &task.checks).peekable();
    if checks.peek().is_some() && checks.all(|check| check.passed) {
        line.push_str(". All checks passed");
    }
    News::new(Kind::Job, format!("run:{}", run.id), &run.goal)
        .line(&line)
        .opens(Open::Run(run.id.clone()))
}

/// Tasks and runs that ended since they were last looked at. A run seen for the first time says nothing.
fn orchestrator(app: &mut App) {
    let mut news = Vec::new();
    let mut seen = HashMap::new();
    for run in app.orch_runs() {
        let before = app.news.runs.get(&run.id);
        let mut steps = HashMap::new();
        for step in &run.tasks {
            let done = match step.state {
                TaskState::Done => true,
                TaskState::Failed => false,
                _ => continue,
            };
            if before.is_some_and(|before| before.steps.get(&step.id) != Some(&done)) {
                news.push(step_news(run, step, done));
            }
            steps.insert(step.id.clone(), done);
        }
        if run.state == RunState::Done && before.is_some_and(|b| b.state != RunState::Done) {
            news.push(run_news(run));
        }
        let state = run.state;
        seen.insert(run.id.clone(), Seen { state, steps });
    }
    app.news.runs = seen;
    for news in news {
        tell(app, news);
    }
}

/// Reads the helpers of the open agent sessions off the window's thread.
fn read(app: &mut App, now: Instant) -> Task<Msg> {
    if app.news.reading || app.settings.news.show == Show::Off {
        return Task::none();
    }
    let busy = app.news.spans.values().any(|s| s.stopped_ms.is_none()) || running(app) > 0;
    let every = if busy { READ_BUSY } else { READ_QUIET };
    if app
        .news
        .read_at
        .is_some_and(|at| now.saturating_duration_since(at) < every)
    {
        return Task::none();
    }
    app.news.read_at = Some(now);
    let Some(homes) = app.locations.sessions.clone() else {
        return Task::none();
    };
    let sessions: Vec<_> = app
        .panes
        .iter()
        .filter(|pane| !pane.ended())
        .filter_map(|pane| {
            let request = super::session::request_for(pane)?;
            let agent = crate::chat_log::agent_name(request.agent);
            let id = request.session_id?;
            Some((pane.snapshot.session.0, agent, id, request.folder))
        })
        .take(SESSIONS_MAX)
        .collect();
    if sessions.is_empty() {
        return Task::none();
    }
    app.news.reading = true;
    let reader = app.news.reader.clone();
    crate::work::perform(
        async move {
            tokio::task::spawn_blocking(move || {
                let Ok(mut reader) = reader.lock() else {
                    return Vec::new();
                };
                sessions
                    .into_iter()
                    .map(|(session, agent, id, folder)| {
                        (session, found(&mut reader, &homes, agent, &id, &folder))
                    })
                    .collect()
            })
            .await
            .unwrap_or_default()
        },
        |reads| Msg::News(NewsMsg::Read(reads)),
    )
}

/// The other agent's workers and the session's own sub-agents, each once, as In this chat lists them.
fn found(
    reader: &mut ChatReader,
    homes: &SessionHomes,
    agent: &str,
    id: &str,
    folder: &str,
) -> Option<Vec<Found>> {
    let data = dawsha_supervisor::paths::data_dir();
    let now = Instant::now();
    let workers = reader
        .workers(homes, &data, agent, id, folder, now)
        .unwrap_or_default();
    let helpers = reader.helpers_of(homes, agent, id, folder, now).ok()?;
    let mut found: Vec<Found> = workers
        .into_iter()
        .map(|worker| Found {
            maker: match worker.agent {
                AgentKind::Claude => Maker::Claude,
                AgentKind::Codex => Maker::Codex,
            },
            id: worker.id,
            name: worker.title,
            state: worker.state,
            started_ms: worker.started_at_ms,
            ended_ms: worker.ended_at_ms,
        })
        .collect();
    for helper in helpers {
        if found.iter().any(|each| each.id == helper.id) {
            continue;
        }
        let name = if helper.label.is_empty() {
            helper.activity
        } else {
            helper.label
        };
        found.push(Found {
            maker: maker_of_kind(agent),
            id: helper.id,
            name,
            state: match helper.status.as_str() {
                "running" => WorkerState::Running,
                "failed" => WorkerState::Failed,
                "stopped" => WorkerState::Stopped,
                _ => WorkerState::Done,
            },
            started_ms: helper.started_at_ms,
            ended_ms: helper.ended_at_ms,
        });
    }
    Some(found)
}

/// The helpers that ended since the last read of their session. The first read of a session says nothing.
fn ended<'a>(before: Option<&[Found]>, found: &'a [Found]) -> Vec<&'a Found> {
    let Some(before) = before else {
        return Vec::new();
    };
    found
        .iter()
        .filter(|each| each.state != WorkerState::Running)
        .filter(|each| {
            before
                .iter()
                .find(|was| was.id == each.id)
                .is_none_or(|was| was.state == WorkerState::Running)
        })
        .collect()
}

fn loaded(app: &mut App, reads: Vec<Read>) {
    app.news.reading = false;
    let mut over = Vec::new();
    for (session, found) in reads {
        let Some(found) = found else {
            continue;
        };
        let before = app.news.helpers.get(&session).map(Vec::as_slice);
        over.extend(
            ended(before, &found)
                .into_iter()
                .map(|each| (session, each.clone())),
        );
        app.news.helpers.insert(session, found);
    }
    let panes = &app.panes;
    app.news
        .helpers
        .retain(|session, _| panes.iter().any(|p| p.snapshot.session.0 == *session));
    for (session, each) in over {
        let left = running(app);
        let news = match each.state {
            WorkerState::Done => {
                let mut line = maker_name(each.maker).to_string();
                if each.ended_ms > each.started_ms {
                    line = format!("{line}, {}", minutes(each.started_ms, each.ended_ms));
                }
                if left > 0 {
                    line = format!("{line}. {left} still working");
                }
                News::new(Kind::Done, format!("helper:{}", each.id), &each.name).line(&line)
            }
            WorkerState::Failed => {
                News::new(Kind::Failed, format!("helper:{}", each.id), &each.name)
                    .line("It reported an error")
            }
            WorkerState::Running | WorkerState::Stopped => continue,
        };
        tell(
            app,
            news.by(each.maker).worker().opens(Open::Session(session)),
        );
    }
    refresh(app, Instant::now());
}

fn working_steps(app: &App) -> impl Iterator<Item = &Step> {
    app.orch_runs()
        .iter()
        .filter(|run| run.is_open())
        .flat_map(|run| &run.tasks)
        .filter(|task| matches!(task.state, TaskState::Working | TaskState::Checking))
}

fn running(app: &App) -> usize {
    let helpers = app.news.helpers.values().flatten();
    helpers
        .filter(|each| each.state == WorkerState::Running)
        .count()
        + working_steps(app).count()
}

/// The running workers first, then those that finished a little while ago.
fn rows(app: &App) -> (Vec<Row>, usize) {
    let now = now_ms();
    let mut rows: Vec<Row> = app
        .news
        .helpers
        .iter()
        .flat_map(|(session, found)| found.iter().map(move |each| (*session, each)))
        .filter(|(_, each)| {
            each.state == WorkerState::Running
                || (each.state == WorkerState::Done && now - each.ended_ms < LISTED_MS)
        })
        .map(|(session, each)| {
            let running = each.state == WorkerState::Running;
            Row {
                session: Some(session),
                maker: each.maker,
                name: crate::news::one_line(&each.name, 60),
                about: if running {
                    format!("{} so far", minutes(each.started_ms, now))
                } else {
                    format!("done in {}", minutes(each.started_ms, each.ended_ms))
                },
                running,
            }
        })
        .collect();
    rows.extend(working_steps(app).map(|task| Row {
        session: task.session.as_ref().and_then(|id| id.parse().ok()),
        maker: maker_of_kind(&task.agent.kind),
        name: crate::news::one_line(&task.title, 60),
        about: format!("{} so far", minutes(task.started.unwrap_or(now), now)),
        running: true,
    }));
    rows.sort_by(|a, b| (!a.running, &a.name).cmp(&(!b.running, &b.name)));
    let more = rows.len().saturating_sub(ROWS_MAX);
    rows.truncate(ROWS_MAX);
    (rows, more)
}

/// Whether a question is already in front of the person.
fn covered(app: &App, ask: &News) -> bool {
    let note = app
        .pip_life
        .note
        .as_ref()
        .filter(|note| note.kind == NoteKind::Ask);
    let noted = |act: &dyn Fn(&PipAct) -> bool| {
        note.is_some_and(|note| note.actions.iter().any(|(_, a)| act(a)))
    };
    match &ask.open {
        Open::Session(session) => {
            app.chat_on_screen(SessionId(*session))
                || noted(&|act| matches!(act, PipAct::Open(s) if s == session))
        }
        Open::Run(run) => {
            app.orch_page_on_screen(run)
                || noted(&|act| matches!(act, PipAct::OpenRun(r, _) if r == run))
        }
        _ => false,
    }
}

fn face(app: &App) -> Option<Face> {
    if app.settings.news.show == Show::Off || (with_companion(app) && speaking(app)) {
        return None;
    }
    if let Some(items) = app.news.board.front(|ask| covered(app, ask)) {
        return Some(Face::Pill(items));
    }
    match running(app) {
        0 => None,
        _ if app.news.list => {
            let (rows, more) = rows(app);
            Some(Face::List(rows, more))
        }
        count => Some(Face::Count(count)),
    }
}

fn refresh(app: &mut App, now: Instant) {
    let next = face(app);
    if next == app.news.face {
        return;
    }
    let before = std::mem::replace(&mut app.news.face, next);
    if app.news.face.is_some() {
        app.news.gone = None;
    } else {
        app.news.gone = before.map(|face| (face, now));
        app.news.hovered = false;
        app.news.list = false;
    }
}

fn open(app: &mut App, open: Open) -> Task<Msg> {
    match open {
        Open::Session(session) => match app
            .panes
            .iter()
            .position(|pane| pane.snapshot.session.0 == session)
        {
            Some(index) => super::home::home_open(app, index),
            None => Task::none(),
        },
        Open::Run(run) => update(app, Msg::OrchUi(crate::orch::OrchUiMsg::Open(run))),
        Open::Missions => update(app, Msg::SetLayout(Layout::Missions)),
        Open::Releases => update(app, Msg::SetLayout(Layout::Delivery)),
        Open::Nothing => Task::none(),
    }
}

pub(super) fn news_update(app: &mut App, message: NewsMsg) -> Task<Msg> {
    let task = match message {
        NewsMsg::Read(reads) => {
            loaded(app, reads);
            Task::none()
        }
        NewsMsg::Hover(over) => {
            app.news.hovered = over;
            Task::none()
        }
        NewsMsg::List(shown) => {
            app.news.list = shown;
            Task::none()
        }
        NewsMsg::Press(target, key) => {
            app.news.board.dismiss(&key);
            app.news.list = false;
            app.news.hovered = false;
            open(app, target)
        }
        NewsMsg::Show(show) => {
            change_settings(app, |s| s.news.show = show);
            app.news.board = Board::default();
            Task::none()
        }
        NewsMsg::Place(place) => {
            change_settings(app, |s| s.news.place = place);
            Task::none()
        }
    };
    refresh(app, Instant::now());
    task
}

#[cfg(test)]
mod tests {
    use super::*;

    fn helper(id: &str, state: WorkerState) -> Found {
        Found {
            id: id.to_string(),
            maker: Maker::Claude,
            name: id.to_string(),
            state,
            started_ms: 0,
            ended_ms: 0,
        }
    }

    #[test]
    fn a_helper_is_news_when_it_ends_and_not_when_first_read() {
        let first = [
            helper("a", WorkerState::Running),
            helper("b", WorkerState::Done),
        ];
        assert!(ended(None, &first).is_empty());
        let next = [
            helper("a", WorkerState::Done),
            helper("b", WorkerState::Done),
            helper("c", WorkerState::Failed),
        ];
        let over: Vec<&str> = ended(Some(&first), &next)
            .iter()
            .map(|each| each.id.as_str())
            .collect();
        assert_eq!(over, ["a", "c"]);
    }
}
