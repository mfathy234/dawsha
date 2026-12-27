//! The steps after a task's checks, in the window: the task is tried in the app by its own agent, other agents try to
//! break the finished work and report what they find, and sessions Dawsha added never hold a run for ever. Agents
//! only show and report here; nothing they say starts, merges or agrees to anything.

use super::change::{advance, change, end_session, night, now_ms, open_session, put, run_of, tell};
use super::git::WeedMade;
use super::state::TaskKey;
use super::tools::{read, send, Caller};
use super::{finish, shots, weeding, OrchestratorMsg};
use crate::app::{App, Msg};
use dawsha_cli::Reply;
use dawsha_orchestrator::factory::{Role, Trying};
use dawsha_orchestrator::steps::{self, Said, Tried};
use dawsha_orchestrator::{flow, prompts, questions, Run, TaskState};
use dawsha_status::rules::RuleState;
use iced::Task;
use serde::Deserialize;
use serde_json::{json, Value};
use std::sync::mpsc::Sender;
use std::time::{Duration, Instant};

/// How long an agent has to try its task in the app.
const TRY_WAIT: Duration = Duration::from_secs(15 * 60);
/// An agent that rests this long without showing anything is not going to.
const TRY_RESTS: Duration = Duration::from_secs(90);
/// A session never seen working counts as resting from this long after it was asked.
const TRY_GRACE: Duration = Duration::from_secs(2 * 60);
/// How long one agent may try to break the work, in milliseconds.
const BREAK_WAIT: i64 = 45 * 60 * 1000;
const ENDED: &str = "This work has ended.";
const BUSY: &str = "Dawsha is still looking at your last call. Try again in a moment.";
const ALL_DONE: &str =
    "Every task is done and merged into the run's branch. Say in a few lines what was done.";

/// One task of one run.
#[derive(Debug, Clone)]
pub struct Of {
    pub run: String,
    pub task: String,
}

impl Of {
    pub(super) fn new(run: &str, task: &str) -> Self {
        Self {
            run: run.to_string(),
            task: task.to_string(),
        }
    }

    pub(super) fn key(&self) -> TaskKey {
        (self.run.clone(), self.task.clone())
    }
}

/// What the work beside the window's thread brings back.
#[derive(Debug, Clone)]
pub enum FactoryMsg {
    /// The picture of something tried was kept under this id, or why not.
    Tried(Of, Showed, Result<String, String>, Sender<Reply>),
    /// The same for the picture of a finding.
    Found(Of, Reported, Result<String, String>, Sender<Reply>),
    /// A clean-up with this title was checked and committed, or put back.
    Weeded(Of, String, Result<WeedMade, String>, Sender<Reply>),
    /// The clean-up of a run is in its branch, or why not.
    Kept(String, String, Result<(), String>),
}

pub(super) fn update(app: &mut App, message: FactoryMsg) -> Task<Msg> {
    match message {
        FactoryMsg::Tried(of, said, result, reply) => {
            app.orchestrator.engine.jobs.remove(&of.key());
            match result {
                Ok(picture) => return keep_tried(app, &of, &said, Some(&picture), &reply),
                Err(error) => send(app, &reply, Err(error)),
            }
        }
        FactoryMsg::Found(of, said, result, reply) => {
            app.orchestrator.engine.jobs.remove(&of.key());
            let kept = keep_found(app, &of, &said, result);
            send(app, &reply, kept);
        }
        FactoryMsg::Weeded(of, title, result, reply) => {
            weeding::weeded(app, &of, &title, result, &reply);
        }
        FactoryMsg::Kept(run, weed, result) => weeding::kept(app, &run, &weed, result),
    }
    Task::none()
}

/// What the engine saw of an agent that tries its task in the app.
#[derive(Debug, Clone, Copy)]
pub(super) struct Trial {
    until: Instant,
    seen: Instant,
    worked: bool,
    idle_since: Option<Instant>,
}

impl Trial {
    fn new(now: Instant) -> Self {
        Self {
            until: now + TRY_WAIT,
            seen: now,
            worked: false,
            idle_since: None,
        }
    }

    /// Whether the wait is over: the time is up, or the agent rests without having shown anything.
    fn over(&mut self, activity: Option<RuleState>, now: Instant) -> bool {
        let working = matches!(activity, Some(RuleState::Working));
        let resting = !matches!(activity, Some(RuleState::Working | RuleState::Blocked));
        self.worked |= working;
        let begun = self.worked || now.duration_since(self.seen) >= TRY_GRACE;
        self.idle_since = (resting && begun).then(|| self.idle_since.unwrap_or(now));
        let rested = self
            .idle_since
            .is_some_and(|at| now.duration_since(at) >= TRY_RESTS);
        rested || now >= self.until
    }
}

fn activity_of(app: &App, id: &str, task: &str) -> Option<Option<RuleState>> {
    let session = open_session(app, id, Some(task))?;
    let pane = app.panes.iter().find(|p| p.snapshot.session == session)?;
    Some(pane.activity)
}

/// Whether the task's session can call Dawsha's tools at all.
fn has_tools(app: &App, id: &str, task: &str) -> bool {
    open_session(app, id, Some(task)).is_some_and(|session| {
        app.panes.iter().any(|pane| {
            pane.snapshot.session == session && pane.kind != crate::pane::Kind::Antigravity
        })
    })
}

/// The task's checks passed. True when its agent now tries it in the app, so nothing else happens to it yet.
pub(super) fn try_it(app: &mut App, id: &str, task: &str) -> bool {
    let Some(run) = run_of(app, id) else {
        return false;
    };
    let Some(held) = run.task(task) else {
        return false;
    };
    if held.trying == Trying::Now {
        return true;
    }
    let wanted = run.steps.try_it
        && matches!(held.role, Role::Build | Role::Fix)
        && held.trying == Trying::No;
    if !wanted {
        return false;
    }
    let able = app.settings.orchestrator.tool_on("tried") && has_tools(app, id, task);
    if !able || !tell(app, id, Some(task), &prompts::try_it()) {
        change(app, id, |run| steps::try_ended(run, task, Trying::Skipped));
        return false;
    }
    change(app, id, |run| steps::try_now(run, task));
    let trial = Trial::new(Instant::now());
    app.orchestrator
        .engine
        .trials
        .insert(Of::new(id, task).key(), trial);
    true
}

/// Trying is over, one way or the other: the files are looked at once more, so nothing unchecked is ever merged.
fn tried_out(app: &mut App, of: &Of, how: Trying) -> Task<Msg> {
    app.orchestrator.engine.trials.remove(&of.key());
    change(app, &of.run, |run| steps::try_ended(run, &of.task, how));
    finish::inspect(app, &of.run, &of.task)
}

/// Follows the agents that try their task in the app. One that is gone, rests or takes too long is not waited for.
pub(super) fn follow_trials(app: &mut App, id: &str, now: Instant) -> Vec<Task<Msg>> {
    let Some(run) = run_of(app, id) else {
        return Vec::new();
    };
    let trying = |task: &&dawsha_orchestrator::Task| {
        task.state == TaskState::Checking && task.trying == Trying::Now
    };
    let mut tasks = Vec::new();
    for task in run.tasks.iter().filter(trying) {
        let of = Of::new(id, &task.id);
        if app.orchestrator.engine.jobs.contains(&of.key()) {
            continue;
        }
        let held = app.orchestrator.engine.trials.get(&of.key()).copied();
        let mut trial = held.unwrap_or_else(|| Trial::new(now));
        let over = activity_of(app, id, &task.id).is_none_or(|activity| trial.over(activity, now));
        if over {
            let line = "Went on without a picture: the task was not shown in the app in time.";
            change(app, id, |run| {
                questions::decided(run, Some(&task.id), line, now_ms())
            });
            tasks.push(tried_out(app, &of, Trying::Skipped));
        } else {
            app.orchestrator.engine.trials.insert(of.key(), trial);
        }
    }
    tasks
}

/// What a task forgets when a round of it fails or it is stopped.
pub(super) fn forget(app: &mut App, id: &str, task: &str) {
    let key = Of::new(id, task).key();
    app.orchestrator.engine.trials.remove(&key);
    app.orchestrator.engine.said.remove(&key);
}

/// What a run's tasks forget when the run ends or leaves the list.
pub(super) fn forget_run(app: &mut App, id: &str) {
    let engine = &mut app.orchestrator.engine;
    engine.trials.retain(|(run, _), _| run != id);
    engine.said.retain(|(run, _), _| run != id);
}

/// The line a fix said about its new test. It counts only once the fix passed its checks and is merged.
pub(super) fn note_check(app: &mut App, id: &str, task: &str, line: Option<&str>) {
    let fixes =
        run_of(app, id).is_some_and(|run| run.task(task).is_some_and(|t| t.role == Role::Fix));
    let key = Of::new(id, task).key();
    match line.map(str::trim).filter(|line| fixes && !line.is_empty()) {
        Some(line) => app.orchestrator.engine.said.insert(key, line.to_string()),
        None => app.orchestrator.engine.said.remove(&key),
    };
}

/// A fix passed its checks and is merged: the line about its test is kept with the finding.
pub(super) fn mended(app: &mut App, id: &str, task: &str) {
    let key = Of::new(id, task).key();
    app.orchestrator.engine.trials.remove(&key);
    if let Some(line) = app.orchestrator.engine.said.remove(&key) {
        change(app, id, |run| steps::check_said(run, task, &line));
    }
}

/// Tells the Orchestrator what Dawsha added to a run since `before`. It is told; it does not decide.
pub(super) fn moved(app: &mut App, before: &Run) {
    let Some(run) = run_of(app, &before.id) else {
        return;
    };
    let count = |run: &Run, role: Role| run.tasks.iter().filter(|t| t.role == role).count();
    let fixes = count(&run, Role::Fix) - count(before, Role::Fix).min(count(&run, Role::Fix));
    if fixes > 0 {
        let words = format!(
            "Other agents showed {fixes} problem(s) in the finished work. Dawsha fixes each inside the files of the \
             agreed plan. Read them with work_get; you need not start anything."
        );
        tell(app, &run.id, None, &words);
    }
    if run.round > before.round {
        let words = format!(
            "The plan is built. Other agents now try to break it, round {}. You need not start anything.",
            run.round
        );
        tell(app, &run.id, None, &words);
    }
    if before.is_open() && !run.is_open() {
        tell(app, &run.id, None, ALL_DONE);
    }
}

/// Moves a run on once its plan is built, and ends a clean-up session the morning caught.
pub(super) fn settle(app: &mut App, id: &str) -> Task<Msg> {
    let Some(run) = run_of(app, id).filter(|run| run.is_open()) else {
        return Task::none();
    };
    let weed = run
        .tasks
        .iter()
        .find(|task| task.role == Role::Weed && steps::live(task));
    if let Some(weed) = weed.filter(|_| !night(now_ms())) {
        let checking = app
            .orchestrator
            .engine
            .jobs
            .contains(&Of::new(id, &weed.id).key());
        if !checking {
            return ended(app, id, &weed.id, Some("The night ended."));
        }
    }
    put(app, flow::settle(&run, now_ms()));
    moved(app, &run);
    Task::none()
}

/// A session Dawsha added is finished: nothing of its worktree is committed or merged. The run goes on.
pub(super) fn ended(app: &mut App, id: &str, task: &str, why: Option<&str>) -> Task<Msg> {
    let Some(run) = run_of(app, id) else {
        return Task::none();
    };
    let added = |t: &dawsha_orchestrator::Task| matches!(t.role, Role::Break | Role::Weed);
    if !run.task(task).is_some_and(|t| added(t) && steps::live(t)) {
        return Task::none();
    }
    change(app, id, |run| {
        let run = match why {
            Some(why) => flow::stopped(run, task, why, now_ms()),
            None => run.clone(),
        };
        flow::done(&run, task, now_ms())
    });
    app.orchestrator
        .engine
        .watches
        .remove(&Of::new(id, task).key());
    end_session(app, id, Some(task));
    moved(app, &run);
    advance(app, id)
}

/// Ends an agent that has tried to break the work for too long, unless it waits for the person's answer on screen.
pub(super) fn cut(app: &mut App, run: &Run, task: &dawsha_orchestrator::Task) -> Option<Task<Msg>> {
    if task.role != Role::Break {
        return None;
    }
    let late = task.started.is_some_and(|at| now_ms() - at > BREAK_WAIT);
    let asks = matches!(
        activity_of(app, &run.id, &task.id),
        Some(Some(RuleState::Blocked))
    );
    let busy = app
        .orchestrator
        .engine
        .jobs
        .contains(&Of::new(&run.id, &task.id).key());
    (late && !asks && !busy)
        .then(|| ended(app, &run.id, &task.id, Some("Stopped after 45 minutes.")))
}

/// What an agent says it tried in the app.
#[derive(Debug, Clone, Default, Deserialize)]
#[serde(default, deny_unknown_fields)]
pub struct Showed {
    title: String,
    worked: Option<bool>,
    picture: Option<String>,
    note: String,
    nothing_to_see: bool,
}

/// What an agent says it found.
#[derive(Debug, Clone, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Reported {
    title: String,
    what: String,
    #[serde(default)]
    steps: String,
    shown: bool,
    #[serde(default)]
    picture: Option<String>,
    #[serde(default)]
    about: Option<String>,
}

impl Reported {
    fn said<'a>(&'a self, picture: Option<&'a str>) -> Said<'a> {
        Said {
            title: &self.title,
            what: &self.what,
            steps: &self.steps,
            shown: self.shown,
            picture,
            about: self.about.as_deref(),
        }
    }
}

/// Reads the picture at `path` off the window's thread, for the task `of`.
fn read_picture(
    app: &mut App,
    of: &Of,
    path: String,
    into: impl FnOnce(Result<String, String>) -> FactoryMsg + Send + 'static,
) -> Result<Task<Msg>, String> {
    let run = run_of(app, &of.run).ok_or(ENDED)?;
    let held = run.task(&of.task).ok_or(ENDED)?;
    let worktree = held.worktree.clone().ok_or("The task has no worktree.")?;
    let saver = app.orchestrator.engine.saver.as_ref().ok_or(ENDED)?;
    let wanted = shots::Wanted {
        store: saver.store.folder().to_path_buf(),
        run: run.id.clone(),
        project: run.project.clone(),
        worktree,
        path,
    };
    if !app.orchestrator.engine.jobs.insert(of.key()) {
        return Err(BUSY.into());
    }
    Ok(crate::work::perform(
        async move { shots::save(&wanted) },
        move |result| Msg::Orchestrator(OrchestratorMsg::Factory(into(result))),
    ))
}

/// Answers a tool call that failed before any work began.
fn or_refuse(app: &App, reply: &Sender<Reply>, started: Result<Task<Msg>, String>) -> Task<Msg> {
    started.unwrap_or_else(|error| {
        send(app, reply, Err(error));
        Task::none()
    })
}

/// The tool `tried`: the answer goes out once the picture is read.
pub(super) fn tried(
    app: &mut App,
    caller: &Caller,
    arguments: &str,
    reply: Sender<Reply>,
) -> Task<Msg> {
    let started = begin_tried(app, caller, arguments, &reply);
    or_refuse(app, &reply, started)
}

fn begin_tried(
    app: &mut App,
    caller: &Caller,
    arguments: &str,
    reply: &Sender<Reply>,
) -> Result<Task<Msg>, String> {
    let said: Showed = read(arguments)?;
    let of = Of::new(&caller.run, caller.task.as_deref().unwrap_or_default());
    let run = run_of(app, &of.run).ok_or(ENDED)?;
    let held = run.task(&of.task).ok_or(ENDED)?;
    let asked = held.state == TaskState::Checking && held.trying == Trying::Now;
    if !asked && held.state != TaskState::Working {
        return Err("There is nothing to try now. Wait until Dawsha asks you to.".into());
    }
    if said.nothing_to_see {
        if !asked || said.note.trim().is_empty() {
            return Err(
                "Say in note why there is nothing to see, once Dawsha asks you to try it.".into(),
            );
        }
        let line = format!("Not tried in the app: {}", said.note);
        change(app, &of.run, |run| {
            questions::decided(run, Some(&of.task), &line, now_ms())
        });
        let next = "Noted. Dawsha looks at your files once more. Stop here.";
        send(app, reply, Ok(json!({ "noted": true, "next": next })));
        return Ok(tried_out(app, &of, Trying::Skipped));
    }
    let worked = said.worked.ok_or("Say in worked whether it worked.")?;
    let path = said.picture.clone().filter(|path| !path.trim().is_empty());
    if worked && path.is_none() {
        return Err("Give in picture the path of a picture of the result.".into());
    }
    if !worked && said.note.trim().is_empty() {
        return Err("Say in note what went wrong.".into());
    }
    let dry = Tried {
        title: &said.title,
        worked,
        note: &said.note,
        picture: None,
    };
    steps::tried(&run, &of.task, &dry, now_ms())?;
    let Some(path) = path else {
        return Ok(keep_tried(app, &of, &said, None, reply));
    };
    let (place, reply) = (of.clone(), reply.clone());
    read_picture(app, &of, path, move |result| {
        FactoryMsg::Tried(place, said, result, reply)
    })
}

/// Takes pictures that are no longer shown off the disk, beside the window's thread.
fn drop_pictures(app: &mut App, run: &str, gone: Vec<String>) {
    let saver = app.orchestrator.engine.saver.as_ref();
    let store = saver.map(|saver| saver.store.folder().to_path_buf());
    if let (Some(store), false) = (store, gone.is_empty()) {
        let run = run.to_string();
        app.orchestrator.engine.later.push(crate::work::perform(
            async move { shots::forget(&store, &run, &gone) },
            |()| Msg::Orchestrator(OrchestratorMsg::Removed(None)),
        ));
    }
}

/// Keeps what was tried. One asked for by Dawsha moves the task on, or sends it back when it did not work.
fn keep_tried(
    app: &mut App,
    of: &Of,
    said: &Showed,
    picture: Option<&str>,
    reply: &Sender<Reply>,
) -> Task<Msg> {
    let worked = said.worked.unwrap_or(false);
    let tried = Tried {
        title: &said.title,
        worked,
        note: &said.note,
        picture,
    };
    let kept = run_of(app, &of.run)
        .ok_or_else(|| ENDED.to_string())
        .and_then(|run| Ok((steps::tried(&run, &of.task, &tried, now_ms())?, run)));
    let ((next, gone), run) = match kept {
        Ok(kept) => kept,
        Err(error) => {
            send(app, reply, Err(error));
            return Task::none();
        }
    };
    put(app, next);
    drop_pictures(app, &of.run, gone);
    let asked = run
        .task(&of.task)
        .is_some_and(|held| held.state == TaskState::Checking && held.trying == Trying::Now);
    let next = match (asked, worked) {
        (false, _) => "It is kept with your task.",
        (true, true) => "It is kept. Dawsha looks at your files once more. Stop here.",
        (true, false) => {
            "It is kept. Your task goes back to you: fix it, then call `report` with finished true."
        }
    };
    send(app, reply, Ok(json!({ "shown": true, "next": next })));
    if !asked {
        return Task::none();
    }
    if worked {
        return tried_out(app, of, Trying::Done);
    }
    let why = format!(
        "When you tried it in the app, \"{}\" did not work: {}",
        tried.title, tried.note
    );
    finish::fail_round(app, &of.run, &of.task, &why)
}

/// The tool `found`: the answer goes out once the picture, when there is one, is read.
pub(super) fn found(
    app: &mut App,
    caller: &Caller,
    arguments: &str,
    reply: Sender<Reply>,
) -> Task<Msg> {
    let started = begin_found(app, caller, arguments, &reply);
    or_refuse(app, &reply, started)
}

fn begin_found(
    app: &mut App,
    caller: &Caller,
    arguments: &str,
    reply: &Sender<Reply>,
) -> Result<Task<Msg>, String> {
    let said: Reported = read(arguments)?;
    let of = Of::new(&caller.run, caller.task.as_deref().unwrap_or_default());
    let run = run_of(app, &of.run).ok_or(ENDED)?;
    // Asked of the rules first, so no picture is read for what will not be listed.
    let (_, new) = steps::found(&run, &of.task, &said.said(None), now_ms())?;
    let path = said.picture.clone().filter(|path| !path.trim().is_empty());
    let Some(path) = path.filter(|_| new.is_some()) else {
        let kept = keep_found(app, &of, &said, Ok(String::new()));
        send(app, reply, kept);
        return Ok(Task::none());
    };
    let (place, reply) = (of.clone(), reply.clone());
    read_picture(app, &of, path, move |result| {
        FactoryMsg::Found(place, said, result, reply)
    })
}

/// Lists a finding. One whose picture could not be read is listed without it.
fn keep_found(
    app: &mut App,
    of: &Of,
    said: &Reported,
    picture: Result<String, String>,
) -> Result<Value, String> {
    let run = run_of(app, &of.run).ok_or(ENDED)?;
    let (picture, problem) = match picture {
        Ok(id) => (Some(id), None),
        Err(error) => (None, Some(error)),
    };
    let (next, id) = steps::found(&run, &of.task, &said.said(picture.as_deref()), now_ms())?;
    put(app, next);
    let Some(id) = id else {
        return Ok(
            json!({ "listed": false, "note": "A finding with this title is on the list already." }),
        );
    };
    let note = match (&problem, said.shown) {
        (Some(problem), _) => format!("It is listed without its picture. {problem}"),
        (None, true) => "It is listed. Dawsha has it fixed after you are done.".to_string(),
        (None, false) => "It is listed as not shown, so nobody is sent to fix it.".to_string(),
    };
    Ok(json!({ "listed": true, "finding": id, "note": note }))
}
