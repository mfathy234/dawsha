//! The window's tick for the Orchestrator: starts under way, waiting questions, the night's hours, usage limits, lost and
//! silent sessions, and what may start next. With nothing on the list it does nothing.

use super::change::{advance, change, now_ms, open_session, put, run_of, tell};
use super::{finish, launch, tools};
use crate::app::files::scm::baseline_key;
use crate::app::{App, Msg};
use crate::chat_compose::limit_of;
use dawsha_core::ids::SessionId;
use dawsha_orchestrator::{flow, questions, Run, RunState, TaskState};
use dawsha_status::rules::RuleState;
use iced::Task;
use std::collections::HashMap;
use std::time::{Duration, Instant};

const SCAN_EVERY: Duration = Duration::from_secs(1);
/// Time for the sessions that outlived the window to appear before one counts as closed.
const SETTLE: Duration = Duration::from_secs(15);
/// A worker that stopped without a report is reminded after this long.
const NUDGE_AFTER: Duration = Duration::from_secs(90);
/// And one that stays silent is taken as finished; the checks decide.
const GIVE_UP_AFTER: Duration = Duration::from_secs(5 * 60);
/// An agent without Dawsha's tools is finished once it rests this long after working.
const RESTS_AFTER: Duration = Duration::from_secs(30);
const REMINDER: &str =
    "If your task is complete, call `report` with finished true. If you are stuck, call `ask`.";

/// What the engine saw of one working task's session.
#[derive(Debug, Default, Clone, Copy)]
pub(super) struct Watch {
    worked: bool,
    idle_since: Option<Instant>,
    reminded: bool,
}

/// The open panes by the key a run saves.
fn keys(app: &App) -> HashMap<String, SessionId> {
    app.panes
        .iter()
        .filter(|pane| !pane.ended())
        .filter_map(|pane| {
            let session = pane.snapshot.session;
            let launch = pane.launch.as_ref()?;
            Some((baseline_key(session, launch.started_at), session))
        })
        .collect()
}

/// Says which run and task each open pane belongs to.
fn bind(app: &mut App, keys: &HashMap<String, SessionId>) {
    let held: Vec<(SessionId, String, Option<String>)> =
        app.orchestrator
            .runs
            .iter()
            .flat_map(|run| {
                let own = run.session.iter().map(move |key| (key, run, None));
                let tasks = run.tasks.iter().filter_map(move |task| {
                    Some((task.session.as_ref()?, run, Some(task.id.clone())))
                });
                own.chain(tasks)
                    .filter_map(|(key, run, task)| Some((*keys.get(key)?, run.id.clone(), task)))
            })
            .collect();
    for (session, run, task) in held {
        app.orchestrator.bind(session, &run, task.as_deref());
    }
}

/// After a restart: sessions still open are found again, the others' tasks are stopped with Retry. Nothing starts
/// here; an approved run goes on by itself from the next scan.
fn recover(app: &mut App) {
    let keys = keys(app);
    bind(app, &keys);
    let runs: Vec<_> = app.orchestrator.runs.clone();
    let now = now_ms();
    for run in runs.iter().filter(|run| run.is_open()) {
        let next = flow::recover(run, |key| keys.contains_key(key), now);
        let planner = next.session.as_ref().is_some_and(|k| keys.contains_key(k));
        let next = if next.state == RunState::Planning && !planner {
            flow_paused(next)
        } else {
            next
        };
        put(app, next);
    }
    app.orchestrator.engine.recovered = true;
}

/// A plan that was never written waits for Carry on.
fn flow_paused(run: Run) -> Run {
    Run {
        state: RunState::Paused,
        ..run
    }
}

pub fn tick(app: &mut App, now: Instant) -> Task<Msg> {
    let later = Task::batch(std::mem::take(&mut app.orchestrator.engine.later));
    Task::batch([later, follow_all(app, now)])
}

fn follow_all(app: &mut App, now: Instant) -> Task<Msg> {
    let engine = &app.orchestrator.engine;
    if app.orchestrator.runs.is_empty() && engine.launches.is_empty() && engine.asks.is_empty() {
        return Task::none();
    }
    let first = *app.orchestrator.engine.first_tick.get_or_insert(now);
    launch::advance_all(app, now);
    tools::expire(app, now);
    let engine = &app.orchestrator.engine;
    if engine.saver.is_none() || !app.settings.orchestrator.enabled {
        return Task::none();
    }
    let early = engine
        .scanned
        .is_some_and(|at| now.duration_since(at) < SCAN_EVERY);
    let settling = !engine.recovered && now.duration_since(first) < SETTLE;
    if early || settling {
        return Task::none();
    }
    app.orchestrator.engine.scanned = Some(now);
    if !app.orchestrator.engine.recovered {
        recover(app);
    }
    if let Some(error) = app
        .orchestrator
        .engine
        .saver
        .as_ref()
        .and_then(super::saver::Saver::take_error)
    {
        app.status = error;
    }
    let open: Vec<SessionId> = app.panes.iter().map(|p| p.snapshot.session).collect();
    app.orchestrator.keep(|session| open.contains(&session));
    let keys = keys(app);
    bind(app, &keys);
    let ids: Vec<String> = app
        .orchestrator
        .runs
        .iter()
        .filter(|run| run.is_open())
        .map(|run| run.id.clone())
        .collect();
    let mut tasks = Vec::new();
    for id in ids {
        launch::keep_hours(app, &id);
        tasks.extend(follow(app, &id, now));
        hand_to_person(app, &id);
        tasks.extend(overdue(app, &id, now));
        tasks.push(advance(app, &id));
    }
    Task::batch(tasks)
}

/// With the Orchestrator's session gone, open questions go to the person.
fn hand_to_person(app: &mut App, id: &str) {
    if open_session(app, id, None).is_some()
        || app
            .orchestrator
            .engine
            .launches
            .iter()
            .any(|l| l.of(id, None))
    {
        return;
    }
    change(app, id, |run| {
        run.questions
            .iter()
            .filter(|q| q.answer.is_none() && !q.for_person)
            .fold(run.clone(), |run, q| {
                questions::to_person(&run, &q.id).unwrap_or(run)
            })
    });
}

/// Passed work the Orchestrator did not look at in time is taken as it is.
fn overdue(app: &mut App, id: &str, now: Instant) -> Vec<Task<Msg>> {
    let late: Vec<String> = app
        .orchestrator
        .engine
        .reviews
        .iter()
        .filter(|((run, _), until)| {
            run == id && (now >= **until || open_session(app, id, None).is_none())
        })
        .map(|((_, task), _)| task.clone())
        .collect();
    late.iter()
        .map(|task| {
            change(app, id, |run| {
                let line = "Took the work as it passed its checks, without a review.";
                questions::decided(run, Some(task), line, now_ms())
            });
            finish::integrate(app, id, task)
        })
        .collect()
}

/// Follows the sessions of the tasks that work.
fn follow(app: &mut App, id: &str, now: Instant) -> Vec<Task<Msg>> {
    let Some(run) = run_of(app, id) else {
        return Vec::new();
    };
    let mut tasks = Vec::new();
    for task in &run.tasks {
        if !matches!(task.state, TaskState::Working | TaskState::Limited { .. }) {
            continue;
        }
        let starting = app
            .orchestrator
            .engine
            .launches
            .iter()
            .any(|l| l.of(id, Some(&task.id)));
        if starting {
            continue;
        }
        let session = open_session(app, id, Some(&task.id));
        let pane = session.and_then(|s| app.panes.iter().find(|p| p.snapshot.session == s));
        let (Some(session), Some(pane)) = (session, pane) else {
            let why = "The session was closed before it finished.";
            change(app, id, |run| flow::stopped(run, &task.id, why, now_ms()));
            tools::release(app, id, Some(&task.id));
            tell(
                app,
                id,
                None,
                &format!("The task {} stopped: {why}", task.id),
            );
            continue;
        };
        let working = matches!(pane.activity, Some(RuleState::Working));
        let resting = !matches!(pane.activity, Some(RuleState::Working | RuleState::Blocked));
        let status = pane
            .agent_session
            .as_ref()
            .and_then(|agent| app.live.statuses.get(agent));
        let wait = app.carry_on.limits.waiting_until(session);
        let limit = limit_of(status, now_ms()).map(|limit| limit.resets_at);
        let tools = pane.kind != crate::pane::Kind::Antigravity;
        match (&task.state, wait.map(Some).or(limit)) {
            (TaskState::Working, Some(until)) if !working => {
                change(app, id, |run| flow::limited(run, &task.id, until, now_ms()));
                continue;
            }
            (TaskState::Limited { until }, _) => {
                let over = wait.is_none() && until.is_some_and(|at| at <= now_ms());
                if working || over {
                    change(app, id, |run| flow::carried_on(run, &task.id, now_ms()));
                }
                continue;
            }
            _ => {}
        }
        let asking = app
            .orchestrator
            .engine
            .asks
            .iter()
            .any(|a| a.run == id && a.task == task.id);
        let key = (id.to_string(), task.id.clone());
        let held = app.orchestrator.engine.watches.get(&key).copied();
        let mut watch = held.unwrap_or_default();
        watch.worked |= working;
        watch.idle_since =
            (resting && watch.worked && !asking).then(|| watch.idle_since.unwrap_or(now));
        let rested = watch.idle_since.map(|at| now.duration_since(at));
        let mut finished = false;
        if let Some(rested) = rested {
            if !tools {
                finished = rested >= RESTS_AFTER;
            } else if !watch.reminded && rested >= NUDGE_AFTER {
                watch.reminded = tell(app, id, Some(&task.id), REMINDER);
                watch.idle_since = Some(now);
            } else {
                finished = watch.reminded && rested >= GIVE_UP_AFTER;
            }
        }
        app.orchestrator.engine.watches.insert(key, watch);
        if finished {
            change(app, id, |run| {
                flow::report(run, &task.id, &[], None, true, now_ms())
                    .unwrap_or_else(|_| run.clone())
            });
            tasks.push(finish::inspect(app, id, &task.id));
        }
    }
    tasks
}
