//! Starting a session of a run: its branch and worktree off the window's thread, the agent, and the prompt once its
//! input box is up. A question on screen is the person's to answer; nothing is typed while one shows.

use super::change::{change, night, now_ms, run_of, tell};
use super::git::{self, TaskPlace};
use super::OrchestratorMsg;
use crate::app::files::scm::baseline_key;
use crate::app::{App, Msg, LAUNCHERS};
use crate::mcp_attach;
use crate::pane::Kind;
use dawsha_core::ids::SessionId;
use dawsha_core::message::Message;
use dawsha_orchestrator::{flow, prompts, Agent, RunState, TaskState};
use iced::Task;
use std::path::PathBuf;
use std::time::{Duration, Instant};

/// A worktree of a large repository, or a local model, can take long to get ready.
const PREPARE_WAIT: Duration = Duration::from_secs(15 * 60);
const SPAWN_WAIT: Duration = Duration::from_secs(30);
const READY_WAIT: Duration = Duration::from_secs(5 * 60);
/// Request ids apart from the ones of scheduled runs and the "Ask agent" question.
/// Apart from restored panes, drawers, scheduled starts (`1 << 62` up) and tabs.
const REQUEST_BASE: u64 = (1 << 62) + (1 << 60);

const NOT_STARTED: &str = "The session could not be started.";
const NOT_READY: &str = "The agent was not ready, so the prompt was not sent.";
const EXITED: &str = "The agent exited before it got its task.";
const TYPED: &str = "You typed in the session before its task was sent. Start it again to send it.";
const NOT_SUBMITTED: &str = "The prompt is in the session but was not sent. Press Enter there.";

/// What a session needs before it can start.
#[derive(Debug, Clone)]
pub struct Prepared {
    /// The collecting branch and the commit the run started from; set for the Orchestrator's own session.
    pub reserved: Option<(String, String)>,
    /// The task's worktree and branch.
    pub worktree: Option<(String, String)>,
    pub cwd: String,
    pub args: Vec<String>,
}

#[derive(Debug, Clone, Copy)]
pub(super) enum Stage {
    Preparing(Instant),
    Spawning(Instant),
    Waiting(SessionId, Instant),
    Typed(SessionId, Instant),
}

pub(super) struct Launch {
    pub request: u64,
    pub run: String,
    pub task: Option<String>,
    pub stage: Stage,
    /// More words for the prompt: what went wrong the last time, or what the person told the Orchestrator.
    extra: Option<String>,
    prompt: String,
    /// The task had not been started before.
    first: bool,
    /// Stopped or given up; kept so what still arrives for it is put away.
    cancelled: bool,
    /// Words for the session, typed after its first prompt.
    pub later: Vec<String>,
    /// A replacement that may not have full access, whatever restarts or resumes it later.
    capped: bool,
}

impl Launch {
    pub fn of(&self, run: &str, task: Option<&str>) -> bool {
        !self.cancelled && self.run == run && self.task.as_deref() == task
    }
}

/// Where the collecting branch of a run is checked out.
pub(super) fn collect_folder(app: &App, run: &str) -> Option<PathBuf> {
    let saver = app.orchestrator.engine.saver.as_ref()?;
    Some(saver.store.folder().join("work").join(run))
}

fn kind_of(agent: &Agent) -> Kind {
    match agent.kind.as_str() {
        "codex" | "local" => Kind::Codex,
        "agy" => Kind::Antigravity,
        _ => Kind::Claude,
    }
}

fn under_way(app: &App, run: &str, task: Option<&str>) -> bool {
    app.orchestrator
        .engine
        .launches
        .iter()
        .any(|launch| launch.of(run, task))
}

fn claim(app: &mut App, run: &str, task: Option<&str>, extra: Option<String>) -> u64 {
    let engine = &mut app.orchestrator.engine;
    engine.requests += 1;
    let request = REQUEST_BASE + engine.requests;
    engine.launches.push(Launch {
        request,
        run: run.to_string(),
        task: task.map(str::to_string),
        stage: Stage::Preparing(Instant::now() + PREPARE_WAIT),
        extra,
        prompt: String::new(),
        first: false,
        cancelled: false,
        later: Vec::new(),
        capped: false,
    });
    request
}

fn prepared_msg(request: u64) -> impl FnOnce(Result<Prepared, String>) -> Msg + Send + 'static {
    move |result| Msg::Orchestrator(OrchestratorMsg::Prepared(request, result))
}

/// The project's folder inside a task's worktree.
fn inside(worktree: &str, prefix: &str) -> String {
    match prefix.trim_end_matches('/') {
        "" => worktree.to_string(),
        folder => PathBuf::from(worktree)
            .join(folder)
            .to_string_lossy()
            .into_owned(),
    }
}

/// Starts the Orchestrator's own session, in the project's folder.
pub(super) fn start_planner(app: &mut App, id: &str, extra: Option<String>) -> Task<Msg> {
    let Some(run) = run_of(app, id) else {
        return Task::none();
    };
    if under_way(app, id, None) {
        return Task::none();
    }
    let request = claim(app, id, None, extra);
    let more = app.settings.more.clone();
    let reserve = run.base.is_none();
    crate::work::perform(
        async move {
            let reserved = reserve
                .then(|| git::reserve(&run.project, &run.branch))
                .transpose()?;
            Ok(Prepared {
                reserved,
                worktree: None,
                cwd: run.project.clone(),
                args: git::model_args(&run.planner, &more)?,
            })
        },
        prepared_msg(request),
    )
}

/// Starts a task's session in its worktree; a task that was waiting is claimed first.
pub(super) fn start_task(app: &mut App, id: &str, task: &str, again: Option<String>) -> Task<Msg> {
    if under_way(app, id, Some(task)) {
        return Task::none();
    }
    let Some(collect) = collect_folder(app, id) else {
        return Task::none();
    };
    let first = run_of(app, id).is_some_and(|run| {
        run.task(task)
            .is_some_and(|t| t.state == TaskState::Waiting)
    });
    change(app, id, |run| match run.task(task).map(|t| &t.state) {
        Some(TaskState::Waiting) => flow::claim(run, task, now_ms()),
        _ => run.clone(),
    });
    let Some(run) = run_of(app, id) else {
        return Task::none();
    };
    let Some(held) = run.task(task).filter(|t| t.state == TaskState::Working) else {
        return Task::none();
    };
    let agent = held.agent.clone();
    let place = TaskPlace {
        project: run.project.clone(),
        collect,
        run_branch: run.branch.clone(),
        task: task.to_string(),
        held: held.worktree.clone().zip(held.branch.clone()),
    };
    // A task that was tried before is told what went wrong then.
    let again = again.or_else(|| {
        let failed = prompts::failures(&held.checks);
        (!failed.is_empty()).then_some(failed)
    });
    let request = claim(app, id, Some(task), again);
    if let Some(launch) = app.orchestrator.engine.launches.last_mut() {
        launch.first = first;
    }
    let more = app.settings.more.clone();
    crate::work::perform(
        async move {
            let args = git::model_args(&agent, &more)?;
            let (worktree, branch) = git::task_worktree(&place)?;
            Ok(Prepared {
                reserved: None,
                cwd: inside(&worktree, &git::prefix(&place.project)?),
                worktree: Some((worktree, branch)),
                args,
            })
        },
        prepared_msg(request),
    )
}

fn at_request(app: &App, request: u64) -> Option<usize> {
    app.orchestrator
        .engine
        .launches
        .iter()
        .position(|launch| launch.request == request)
}

/// Says why a start did not finish.
fn report_failure(app: &mut App, run: &str, task: Option<&str>, why: &str) {
    match task {
        Some(task) => {
            change(app, run, |run| flow::stopped(run, task, why, now_ms()));
            let words = format!("The task {task} stopped: {why}");
            tell(app, run, None, &words);
        }
        // Carry on starts it again, also when there is no plan yet.
        None => change(app, run, |run| match run.state {
            RunState::Planning => dawsha_orchestrator::Run {
                state: RunState::Paused,
                ..run.clone()
            },
            _ => flow::pause(run),
        }),
    }
    app.status = why.to_string();
}

/// Drops a start and says why.
fn fail(app: &mut App, request: u64, why: &str) {
    let Some(at) = at_request(app, request) else {
        return;
    };
    let launch = app.orchestrator.engine.launches.remove(at);
    report_failure(app, &launch.run, launch.task.as_deref(), why);
}

/// Gives up on a start whose worktree or session may still arrive.
fn abandon(app: &mut App, request: u64, why: &str) {
    let Some(at) = at_request(app, request) else {
        return;
    };
    let launch = &mut app.orchestrator.engine.launches[at];
    launch.cancelled = true;
    let (run, task) = (launch.run.clone(), launch.task.clone());
    report_failure(app, &run, task.as_deref(), why);
}

/// Stops the starts of a task, or of the Orchestrator. One whose session is not there yet is remembered, so the
/// session is ended when it comes.
pub(super) fn cancel(app: &mut App, run: &str, task: Option<&str>) {
    app.orchestrator.engine.launches.retain_mut(|launch| {
        if !launch.of(run, task) {
            return true;
        }
        launch.cancelled = true;
        matches!(launch.stage, Stage::Preparing(_) | Stage::Spawning(_))
    });
}

/// Lets go of an Orchestrator session that never got its prompt, so Carry on starts another.
fn forget_planner(app: &mut App, run: &str, session: SessionId) {
    change(app, run, |run| dawsha_orchestrator::Run {
        session: None,
        ..run.clone()
    });
    app.orchestrator.unbind(session);
}

/// The prompt is not going in by itself. The task goes on: the person has the session in front of them.
fn leave(app: &mut App, request: u64, why: &str) {
    let Some(at) = at_request(app, request) else {
        return;
    };
    let launch = app.orchestrator.engine.launches.remove(at);
    let key = (launch.run, launch.task);
    app.orchestrator.engine.held.insert(key, launch.later);
    app.status = why.to_string();
}

/// The branch and worktree are there: the agent starts.
pub(super) fn prepared(app: &mut App, request: u64, result: Result<Prepared, String>) {
    let Some(at) = at_request(app, request) else {
        return;
    };
    let launch = &app.orchestrator.engine.launches[at];
    let (id, task, extra) = (
        launch.run.clone(),
        launch.task.clone(),
        launch.extra.clone(),
    );
    let (first, cancelled) = (launch.first, launch.cancelled);
    let made = match result {
        Ok(made) => made,
        Err(error) if !cancelled => return fail(app, request, &error),
        Err(_) => {
            app.orchestrator.engine.launches.remove(at);
            return;
        }
    };
    // What the run is now decides, not what it was when this was asked for.
    let current = run_of(app, &id);
    let state = current.as_ref().map(|run| run.state);
    let working = task.as_ref().is_none_or(|task| {
        current
            .as_ref()
            .and_then(|run| run.task(task))
            .is_some_and(|t| t.state == TaskState::Working)
    });
    let paused = first && task.is_some() && state != Some(RunState::Working);
    let open = current.as_ref().is_some_and(|run| run.is_open());
    if cancelled || !open || !working || paused {
        app.orchestrator.engine.launches.remove(at);
        if let (Some(task), Some((worktree, branch))) = (&task, &made.worktree) {
            change(app, &id, |run| flow::placed(run, task, branch, worktree));
            if paused && working && !cancelled {
                change(app, &id, |run| flow::unclaim(run, task));
            }
        }
        return;
    }
    if let Some((branch, base)) = made.reserved.clone() {
        change(app, &id, |run| dawsha_orchestrator::Run {
            branch: branch.clone(),
            base: Some(base.clone()),
            ..run.clone()
        });
    }
    if let (Some(task), Some((worktree, branch))) = (&task, &made.worktree) {
        change(app, &id, |run| {
            let started = run
                .task(task)
                .and_then(|t| t.started)
                .unwrap_or_else(now_ms);
            flow::begin(run, task, branch, worktree, started)
        });
    }
    let Some(run) = run_of(app, &id) else {
        app.orchestrator.engine.launches.remove(at);
        return;
    };
    let rules = app.orchestrator.rules(&run.project).to_vec();
    let (agent, prompt) = match task.as_deref().and_then(|task| run.task(task)) {
        Some(task) => (
            task.agent.clone(),
            prompts::task(&run, task, &rules, extra.as_deref()),
        ),
        None if task.is_none() => {
            let mut prompt = prompts::planner(&run, &rules);
            if !run.tasks.is_empty() {
                prompt.push_str("\nA plan exists already: read it with work_get and do not write it again unless asked.");
            }
            if let Some(extra) = &extra {
                prompt.push_str(&format!("\n\nThe person says: {extra}"));
            }
            (run.planner.clone(), prompt)
        }
        None => return fail(app, request, NOT_STARTED),
    };
    let kind = kind_of(&agent);
    let Some(index) = LAUNCHERS.iter().position(|(of, ..)| *of == kind) else {
        return fail(app, request, NOT_STARTED);
    };
    let planner = task.is_none();
    let mut args = made.args;
    if let Some((own, worker)) = &app.orchestrator.engine.entries {
        let entry = if planner { own } else { worker };
        let own = mcp_attach::orchestrator_args(entry, kind, planner);
        if own.is_empty() && kind == Kind::Codex {
            let why = "Dawsha's folder name has a quote or a percent sign, so Codex cannot get Dawsha's tools.";
            return fail(app, request, why);
        }
        args.extend(own);
    } else if kind != Kind::Antigravity {
        return fail(
            app,
            request,
            "Dawsha's own tools are not ready yet. Try again.",
        );
    }
    let capped = task.as_deref().is_some_and(|task| {
        run_of(app, &id).is_some_and(|run| !dawsha_orchestrator::moves::may_have_full(&run, task))
    });
    let launch = &mut app.orchestrator.engine.launches[at];
    launch.prompt = prompt;
    launch.stage = Stage::Spawning(Instant::now() + SPAWN_WAIT);
    launch.capped = capped;
    if let Some(task) = &task {
        let full = !capped && crate::app::starts_with_full_access(app.settings.full_access, index);
        crate::app::limit_switch::started(app, &id, task, full);
    }
    let main = crate::worktree_setup::Account::Same(None);
    let spawned =
        crate::app::launch::spawn_capped(app, index, args, made.cwd, Some(request), capped, main);
    if spawned.is_none() {
        let why = app.status.clone();
        fail(
            app,
            request,
            if why.is_empty() { NOT_STARTED } else { &why },
        );
    }
}

pub(super) fn spawned(app: &mut App, request: u64, session: Option<SessionId>) {
    let Some(at) = at_request(app, request) else {
        return;
    };
    if app.orchestrator.engine.launches[at].cancelled {
        app.orchestrator.engine.launches.remove(at);
        if let Some(session) = session {
            app.send(Message::Kill { session });
        }
        return;
    }
    let Some(session) = session else {
        return fail(app, request, NOT_STARTED);
    };
    let launch = &mut app.orchestrator.engine.launches[at];
    launch.stage = Stage::Waiting(session, Instant::now() + READY_WAIT);
    let (run, task, capped) = (launch.run.clone(), launch.task.clone(), launch.capped);
    app.orchestrator.bind(session, &run, task.as_deref());
    if capped {
        cap(app, session);
    }
    if let Some(task) = task {
        let engine = &mut app.orchestrator.engine;
        let carried = engine.carried.remove(&(run, task)).unwrap_or_default();
        for (text, send_at) in carried {
            match send_at {
                // Goes in once the new agent has its first prompt.
                None => engine.launches[at].later.push(text),
                Some(_) => {
                    let compose = &mut app.chat.ensure(session).compose;
                    compose.queue(session, text, send_at);
                }
            }
        }
    }
}

/// Marks the session's pane as never to have full access; the mark is saved with the pane. A pane that is not there
/// yet gets it when it appears.
fn cap(app: &mut App, session: SessionId) {
    match app.panes.iter_mut().find(|p| p.snapshot.session == session) {
        Some(pane) => pane.capped = true,
        None => {
            app.orchestrator.engine.to_cap.insert(session);
        }
    }
}

/// A task's pane opens beside the others; the person stays where they are.
pub(in crate::app) fn appeared(app: &mut App, session: SessionId, focused: Option<SessionId>) {
    if app.orchestrator.engine.to_cap.remove(&session) {
        cap(app, session);
    }
    let of_task = app
        .orchestrator
        .run_of(session)
        .is_some_and(|place| place.task.is_some());
    let before = focused.and_then(|held| app.panes.iter().position(|p| p.snapshot.session == held));
    if let Some(index) = before.filter(|_| of_task) {
        app.focused = index;
    }
}

/// Gives the pane its name and writes its key into the run, once the supervisor has said when it started.
fn name_pane(app: &mut App, run: &str, task: Option<&str>, session: SessionId) {
    let Some(key) = app
        .panes
        .iter()
        .find(|pane| pane.snapshot.session == session)
        .and_then(|pane| pane.launch.as_ref())
        .map(|launch| baseline_key(session, launch.started_at))
    else {
        return;
    };
    let Some(held) = run_of(app, run) else {
        return;
    };
    let now = match task {
        Some(task) => held.task(task).and_then(|t| t.session.as_ref()),
        None => held.session.as_ref(),
    };
    if now == Some(&key) {
        return;
    }
    let name = match task {
        Some(task) => held.task(task).map(|t| t.title.clone()),
        None => Some("Orchestrator".to_string()),
    };
    change(app, run, |run| match task {
        Some(task) => flow::in_session(run, task, &key),
        None => dawsha_orchestrator::Run {
            session: Some(key.clone()),
            ..run.clone()
        },
    });
    if let Some(name) = name.and_then(|name| crate::care::clean_name(&name)) {
        crate::app::care::change(app, session.0, |mine| mine.name = Some(name));
    }
}

fn paste(app: &mut App, message: Message) {
    app.orchestrator.engine.pasting = true;
    app.send(message);
    app.orchestrator.engine.pasting = false;
}

/// Whether the session shows a question that is the person's to answer.
pub(in crate::app) fn asks(app: &App, session: SessionId) -> bool {
    let Some(pane) = app.panes.iter().find(|p| p.snapshot.session == session) else {
        return false;
    };
    let tail = crate::app::agent_panes::screen_of(app, session, 30);
    crate::app::pr_watch::refusal_of(pane).is_some()
        || crate::app::pr_watch::asks_approval(pane)
        || crate::chat_compose::detect_terminal_menu(&tail)
}

/// Moves one start on: paste when the agent is ready, then press Enter.
fn advance(app: &mut App, request: u64, now: Instant) {
    let Some(at) = at_request(app, request) else {
        return;
    };
    let launch = &app.orchestrator.engine.launches[at];
    if launch.cancelled {
        return;
    }
    let (run, task) = (launch.run.clone(), launch.task.clone());
    let (session, deadline, typed) = match launch.stage {
        Stage::Preparing(deadline) | Stage::Spawning(deadline) => {
            if now >= deadline {
                abandon(app, request, NOT_STARTED);
            }
            return;
        }
        Stage::Waiting(session, deadline) => (session, deadline, false),
        Stage::Typed(session, submit_at) => (session, submit_at, true),
    };
    name_pane(app, &run, task.as_deref(), session);
    let Some(pane) = app.panes.iter().find(|p| p.snapshot.session == session) else {
        if typed || now >= deadline {
            fail(app, request, EXITED);
        }
        return;
    };
    if pane.ended() {
        return fail(app, request, EXITED);
    }
    if app.orchestrator.engine.typed.contains(&session) {
        if typed {
            return leave(app, request, NOT_SUBMITTED);
        }
        // Without its first prompt the session knows nothing of its work, so it does not count as doing it.
        fail(app, request, TYPED);
        if task.is_none() {
            forget_planner(app, &run, session);
        }
        return;
    }
    let kind = pane.kind;
    let tail = crate::app::agent_panes::screen_of(app, session, 30);
    let asking = asks(app, session);
    if typed {
        if now < deadline {
            return;
        }
        if asking {
            return leave(app, request, NOT_SUBMITTED);
        }
        let later = app.orchestrator.engine.launches.remove(at).later;
        paste(
            app,
            Message::Input {
                session,
                bytes: crate::chat::SUBMIT.to_vec(),
            },
        );
        if task.is_none() {
            // From here on the pane shows the plan and the talk; its switch leads back to the terminal.
            let chat = app.chat.ensure(session);
            chat.start(session, kind);
            chat.shown = true;
        }
        for words in later {
            tell(app, &run, task.as_deref(), &words);
        }
        return;
    }
    if !asking && crate::agent_control::flows::agent_ready(&tail) {
        let launch = &mut app.orchestrator.engine.launches[at];
        launch.stage = Stage::Typed(session, now + crate::chat::submit_delay(kind));
        let text = launch.prompt.clone();
        paste(app, Message::PasteText { session, text });
    } else if asking {
        // The person has all the time they need to answer it.
        app.orchestrator.engine.launches[at].stage = Stage::Waiting(session, now + READY_WAIT);
    } else if now >= deadline {
        fail(app, request, NOT_READY);
    }
}

pub(super) fn advance_all(app: &mut App, now: Instant) {
    let requests: Vec<u64> = app
        .orchestrator
        .engine
        .launches
        .iter()
        .map(|launch| launch.request)
        .collect();
    for request in requests {
        advance(app, request, now);
    }
    if app.orchestrator.engine.launches.is_empty() {
        app.orchestrator.engine.typed.clear();
    }
}

/// Where an approved run stands with the clock.
pub(super) fn keep_hours(app: &mut App, id: &str) {
    let now = now_ms();
    change(app, id, |run| {
        if matches!(run.state, RunState::Scheduled | RunState::Working) {
            flow::clock(run, night(now), now)
        } else {
            run.clone()
        }
    });
}
