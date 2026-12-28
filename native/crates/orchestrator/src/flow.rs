//! Every change of a run and its tasks. Each takes the run as it is and gives the run as it becomes.

use crate::action::Setup;
use crate::factory::{Role, Trying};
use crate::ladder::{self, Next};
use crate::model::{Agent, Check, Report, Run, RunState, Step, Task, TaskState, When};

const GOAL_MAX: usize = 4_000;
const CHECKS_MAX: usize = 8;
const CHECK_OUTPUT: usize = 4_000;
const STEPS_MAX: usize = 30;
const STEP_CHARS: usize = 200;
const SUMMARY_CHARS: usize = 300;
const WORKED_MAX: usize = 400;
/// The agents a run can use; `local` is a model on this PC.
pub const KINDS: [&str; 4] = ["claude", "codex", "agy", "local"];
const NO_TASK: &str = "There is no such task.";
/// The note of a task whose session is not there.
pub const LOST: &str = "Its session was closed before it finished.";
/// The note of a task that was taken as finished because its agent rested without saying so.
pub const UNREPORTED: &str = "Finished without a report.";
/// How long a usage limit of unknown end is waited out before the agent is tried again.
const LIMIT_UNKNOWN: i64 = 60 * 60 * 1000;

pub fn check_agent(agent: &Agent) -> Result<(), String> {
    let model_fits = agent.model.as_deref().is_none_or(|model| {
        model.len() <= 200
            && !model.starts_with('-')
            && model
                .chars()
                .all(|c| c.is_ascii_alphanumeric() || "._-:/@+".contains(c))
    });
    (KINDS.contains(&agent.kind.as_str()) && model_fits)
        .then_some(())
        .ok_or_else(|| "Dawsha cannot start that agent.".into())
}

/// A new run that waits for its plan.
pub fn new_run(setup: &Setup, id: &str, branch: &str, now: i64) -> Result<Run, String> {
    let goal = setup.goal.trim();
    if goal.is_empty() || goal.chars().count() > GOAL_MAX {
        return Err(format!("Write the goal in 1 to {GOAL_MAX} characters."));
    }
    for agent in [&setup.planner, &setup.small, &setup.hard] {
        check_agent(agent)?;
    }
    if setup.planner.kind == "agy" {
        return Err("Antigravity cannot plan, because it cannot use Dawsha's tools.".into());
    }
    Ok(Run {
        id: id.into(),
        project: setup.project.clone(),
        goal: goal.into(),
        when: setup.when,
        ask: setup.ask,
        planner: setup.planner.clone(),
        small: setup.small.clone(),
        hard: setup.hard.clone(),
        checks: setup.checks.iter().take(CHECKS_MAX).cloned().collect(),
        state: RunState::Planning,
        tasks: Vec::new(),
        questions: Vec::new(),
        decisions: Vec::new(),
        worked: Vec::new(),
        session: None,
        branch: branch.into(),
        base: None,
        created: now,
        started: None,
        ended: None,
        steps: setup.steps,
        round: 0,
        findings: Vec::new(),
        weeds: Vec::new(),
        moves: Vec::new(),
    })
}

fn going(run: &Run, night: bool, now: i64) -> Run {
    let waits = run.when == When::Tonight && !night;
    let state = if waits {
        RunState::Scheduled
    } else {
        RunState::Working
    };
    Run {
        state,
        started: run.started.or((!waits).then_some(now)),
        ..run.clone()
    }
}

/// The person agrees to the plan. `night` says whether it is between 23:00 and 07:00.
pub fn approve(run: &Run, night: bool, now: i64) -> Result<Run, String> {
    if run.state != RunState::NeedsApproval || run.tasks.is_empty() {
        return Err("There is no plan waiting for you.".into());
    }
    Ok(settle(&going(run, night, now), now))
}

pub fn pause(run: &Run) -> Run {
    let state = match run.state {
        RunState::Working | RunState::Scheduled => RunState::Paused,
        state => state,
    };
    Run {
        state,
        ..run.clone()
    }
}

pub fn resume(run: &Run, night: bool, now: i64) -> Run {
    if run.state == RunState::Paused {
        going(run, night, now)
    } else {
        run.clone()
    }
}

/// Moves a run set for tonight in and out of its hours. Running steps finish; nothing new starts outside them.
pub fn clock(run: &Run, night: bool, now: i64) -> Run {
    let moves = match run.state {
        RunState::Scheduled => night,
        RunState::Working => run.when == When::Tonight && !night,
        _ => false,
    };
    if moves {
        going(run, night, now)
    } else {
        run.clone()
    }
}

pub(crate) fn map_task(run: &Run, id: &str, change: impl Fn(&Task) -> Task) -> Run {
    let tasks = run
        .tasks
        .iter()
        .map(|task| {
            if task.id == id {
                change(task)
            } else {
                task.clone()
            }
        })
        .collect();
    Run {
        tasks,
        ..run.clone()
    }
}

/// The run with one more stretch of an agent's time.
fn stretch(run: Run, agent: &str, from: Option<i64>, to: i64, waited: bool) -> Run {
    let Some(from) = from.filter(|from| to > *from) else {
        return run;
    };
    let added = Report {
        agent: agent.into(),
        from,
        to,
        waited,
    };
    let skip = run.worked.len().saturating_sub(WORKED_MAX - 1);
    let worked = run
        .worked
        .iter()
        .skip(skip)
        .cloned()
        .chain([added])
        .collect();
    Run { worked, ..run }
}

/// Ends the stretch a working task is in.
fn closed(run: &Run, id: &str, now: i64) -> Run {
    match run.task(id) {
        Some(task) if matches!(task.state, TaskState::Working | TaskState::Checking) => {
            stretch(run.clone(), &task.agent.kind, task.started, now, false)
        }
        _ => run.clone(),
    }
}

/// Done once every task of the plan is, and the steps after building are over. Until then it adds what comes next.
pub fn settle(run: &Run, now: i64) -> Run {
    let weeds = run.steps.weed && run.when == When::Tonight;
    let night = weeds && crate::night::open(now, &chrono::Local);
    crate::steps::onward(run, night, now)
}

/// The person ends the run. Worktrees and branches stay.
pub fn stop(run: &Run, now: i64) -> Run {
    if !run.is_open() {
        return run.clone();
    }
    let ids: Vec<String> = run.tasks.iter().map(|t| t.id.clone()).collect();
    let stopped = ids.iter().fold(run.clone(), |run, id| {
        let going = run.task(id).is_some_and(|t| {
            !matches!(
                t.state,
                TaskState::Waiting | TaskState::Done | TaskState::Failed
            )
        });
        if going {
            halt(&run, id, now)
        } else {
            run
        }
    });
    Run {
        state: RunState::Stopped,
        ended: Some(now),
        ..stopped
    }
}

fn halt(run: &Run, id: &str, now: i64) -> Run {
    map_task(&closed(run, id, now), id, |task| Task {
        state: TaskState::Stopped,
        ended: Some(now),
        ..task.clone()
    })
}

/// Stops one task; its worktree stays.
pub fn stop_task(run: &Run, id: &str, now: i64) -> Result<Run, String> {
    let task = run.task(id).ok_or(NO_TASK)?;
    if matches!(task.state, TaskState::Done | TaskState::Stopped) {
        return Err("That task is not running.".into());
    }
    Ok(halt(run, id, now))
}

/// Does a failed or stopped task again, in the worktree it has.
pub fn retry(run: &Run, id: &str) -> Result<Run, String> {
    let task = run.task(id).ok_or(NO_TASK)?;
    if !matches!(task.state, TaskState::Failed | TaskState::Stopped) || !run.is_open() {
        return Err("Only a failed or stopped task can be done again.".into());
    }
    Ok(map_task(run, id, |task| Task {
        state: TaskState::Waiting,
        attempts: 0,
        session: None,
        checks: Vec::new(),
        ended: None,
        trying: Trying::No,
        ..task.clone()
    }))
}

pub fn set_agent(run: &Run, id: &str, agent: &Agent) -> Result<Run, String> {
    check_agent(agent)?;
    let task = run.task(id).ok_or(NO_TASK)?;
    if matches!(
        task.state,
        TaskState::Working | TaskState::Checking | TaskState::Done
    ) {
        return Err("That task's agent can change before it starts or when it goes back.".into());
    }
    let changed = task.agent != *agent;
    Ok(map_task(run, id, |task| Task {
        agent: agent.clone(),
        session: task.session.clone().filter(|_| !changed),
        // Its session ends with the old agent, so it starts again in its worktree.
        state: match &task.state {
            TaskState::Limited { .. } if changed => TaskState::Waiting,
            state => state.clone(),
        },
        ..task.clone()
    }))
}

/// A claimed task that must not start after all.
pub fn unclaim(run: &Run, id: &str) -> Run {
    map_task(run, id, |task| Task {
        state: TaskState::Waiting,
        attempts: 0,
        started: None,
        ..task.clone()
    })
}

/// A task starts in its worktree; its session follows.
pub fn begin(run: &Run, id: &str, branch: &str, worktree: &str, now: i64) -> Run {
    map_task(run, id, |task| Task {
        state: TaskState::Working,
        branch: Some(branch.into()),
        worktree: Some(worktree.into()),
        attempts: task.attempts.max(1),
        started: Some(now),
        ended: None,
        ..task.clone()
    })
}

/// Claims a task before its worktree is made, so it is not started twice.
pub fn claim(run: &Run, id: &str, now: i64) -> Run {
    map_task(run, id, |task| Task {
        state: TaskState::Working,
        attempts: task.attempts.max(1),
        started: Some(now),
        session: None,
        ended: None,
        ..task.clone()
    })
}

pub fn in_session(run: &Run, id: &str, session: &str) -> Run {
    map_task(run, id, |task| Task {
        session: Some(session.into()),
        ..task.clone()
    })
}

pub(crate) fn cut(text: &str, max: usize) -> String {
    let flat = text.split_whitespace().collect::<Vec<_>>().join(" ");
    if flat.chars().count() <= max {
        return flat;
    }
    let kept: String = flat.chars().take(max.saturating_sub(1)).collect();
    format!("{}…", kept.trim_end())
}

/// What a worker says about itself: its steps, one line of result and whether it is finished.
pub fn report(
    run: &Run,
    id: &str,
    steps: &[(String, bool)],
    summary: Option<&str>,
    finished: bool,
    now: i64,
) -> Result<Run, String> {
    let task = run.task(id).ok_or(NO_TASK)?;
    if !matches!(task.state, TaskState::Working | TaskState::Limited { .. }) {
        return Err("This task is not working now, so nothing was noted.".into());
    }
    let mut spent: i64 = 0;
    let steps: Vec<Step> = steps
        .iter()
        .take(STEPS_MAX)
        .map(|(text, done)| {
            let text = cut(text, STEP_CHARS);
            let known = task
                .steps
                .iter()
                .find(|step| step.text == text)
                .and_then(|step| step.took);
            let took = done
                .then(|| known.or_else(|| task.started.map(|at| (now - at - spent).max(0))))
                .flatten();
            spent += took.unwrap_or(0);
            Step {
                text,
                done: *done,
                took,
            }
        })
        .collect();
    let summary = summary
        .map(|s| cut(s, SUMMARY_CHARS))
        .filter(|s| !s.is_empty());
    Ok(map_task(run, id, |task| Task {
        state: if finished {
            TaskState::Checking
        } else {
            TaskState::Working
        },
        steps: if steps.is_empty() {
            task.steps.clone()
        } else {
            steps.clone()
        },
        summary: summary.clone().or_else(|| task.summary.clone()),
        ..task.clone()
    }))
}

fn kept(checks: &[Check]) -> Vec<Check> {
    checks
        .iter()
        .map(|check| {
            let skip = check.output.chars().count().saturating_sub(CHECK_OUTPUT);
            Check {
                output: check.output.chars().skip(skip).collect(),
                ..check.clone()
            }
        })
        .collect()
}

/// What the checks of a finished task said, and the files it changed.
pub fn checked(run: &Run, id: &str, checks: &[Check], changed: &[String]) -> Run {
    map_task(run, id, |task| Task {
        checks: kept(checks),
        changed: changed.to_vec(),
        ..task.clone()
    })
}

/// A round failed: its checks, a file outside the list, a merge conflict or the Orchestrator sending it back.
pub fn failed_round(run: &Run, id: &str, now: i64) -> (Run, Next) {
    let Some(task) = run.task(id) else {
        return (run.clone(), Next::GiveUp);
    };
    let next = ladder::after_failure(task.attempts);
    let hard = run.hard.clone();
    let run = closed(run, id, now);
    let run = map_task(&run, id, |task| {
        let attempts = task.attempts + 1;
        // What changes now is tried in the app again; a try that was skipped stays skipped.
        let trying = match task.trying {
            Trying::Skipped => Trying::Skipped,
            _ => Trying::No,
        };
        let task = &Task {
            trying,
            ..task.clone()
        };
        match next {
            Next::SameAgain => Task {
                state: TaskState::Working,
                attempts,
                started: Some(now),
                ..task.clone()
            },
            Next::Harder => Task {
                state: TaskState::Working,
                attempts,
                agent: hard.clone(),
                session: None,
                started: Some(now),
                ..task.clone()
            },
            Next::GiveUp => Task {
                state: TaskState::Failed,
                ended: Some(now),
                ..task.clone()
            },
        }
    });
    (run, next)
}

/// The task's work is in the collecting branch.
pub fn done(run: &Run, id: &str, now: i64) -> Run {
    let run = map_task(&closed(run, id, now), id, |task| Task {
        state: TaskState::Done,
        ended: Some(now),
        ..task.clone()
    });
    settle(&run, now)
}

/// A started task that cannot go on: its session is gone or could not be started.
pub fn stopped(run: &Run, id: &str, why: &str, now: i64) -> Run {
    let why = cut(why, SUMMARY_CHARS);
    map_task(&halt(run, id, now), id, |task| Task {
        summary: Some(why.clone()),
        ..task.clone()
    })
}

/// Its agent reached a usage limit.
pub fn limited(run: &Run, id: &str, until: Option<i64>, now: i64) -> Run {
    let Some(task) = run.task(id).filter(|t| t.state == TaskState::Working) else {
        return run.clone();
    };
    let agent = task.agent.kind.clone();
    let run = closed(run, id, now);
    let run = match until {
        Some(until) => stretch(run, &agent, Some(now), until, true),
        None => run,
    };
    let until = Some(until.unwrap_or(now + LIMIT_UNKNOWN));
    map_task(&run, id, |task| Task {
        state: TaskState::Limited { until },
        ..task.clone()
    })
}

/// The agent works again after its limit.
pub fn carried_on(run: &Run, id: &str, now: i64) -> Run {
    map_task(run, id, |task| match task.state {
        TaskState::Limited { .. } => Task {
            state: TaskState::Working,
            started: Some(now),
            ..task.clone()
        },
        _ => task.clone(),
    })
}

/// After the app restarts: a task of the plan whose session is not open any more is stopped, with Retry, and holds the
/// run. One that Dawsha added waits to start again: stopped, it would count as over, and work nobody tried to break
/// would look finished. One that was being tried in the app goes on without a picture. Nothing starts here.
pub fn recover(run: &Run, open: impl Fn(&str) -> bool, now: i64) -> Run {
    let there = |task: &Task| task.session.as_deref().is_some_and(&open);
    let lost: Vec<String> = run
        .tasks
        .iter()
        .filter(|task| {
            let needs_session = match task.state {
                TaskState::NeedsAnswer { .. } => task.branch.is_some(),
                TaskState::Working | TaskState::Limited { .. } => true,
                _ => false,
            };
            needs_session && !there(task)
        })
        .map(|task| task.id.clone())
        .collect();
    let untried: Vec<String> = run
        .tasks
        .iter()
        .filter(|task| task.trying == Trying::Now && !there(task))
        .map(|task| task.id.clone())
        .collect();
    let run = untried.iter().fold(run.clone(), |run, id| {
        crate::steps::try_ended(&run, id, Trying::Skipped)
    });
    lost.iter().fold(run, |run, id| {
        let run = stopped(&run, id, LOST, now);
        let added = run.task(id).is_some_and(|task| task.role != Role::Build);
        match added.then(|| retry(&run, id)) {
            Some(Ok(again)) => again,
            _ => run,
        }
    })
}

/// The worktree a start made for a task that no longer waits for it.
pub fn placed(run: &Run, id: &str, branch: &str, worktree: &str) -> Run {
    map_task(run, id, |task| Task {
        branch: Some(branch.into()),
        worktree: Some(worktree.into()),
        ..task.clone()
    })
}

/// A task taken as lost whose session turned up after all.
pub fn revived(run: &Run, id: &str, now: i64) -> Run {
    map_task(run, id, |task| Task {
        state: TaskState::Working,
        summary: None,
        started: Some(now),
        ended: None,
        ..task.clone()
    })
}
