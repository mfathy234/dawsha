//! What the person asked for, on a screen or on the phone.

use super::change::{advance, change, end_session, night, now_ms, open_session, put, run_of, tell};
use super::{factory, git, launch, tools, weeding};
use crate::app::{App, Msg};
use dawsha_core::local_path::is_local;
use dawsha_orchestrator::{flow, plan, questions, Action, AnsweredBy, RunState, Setup, TaskState};
use iced::Task;
use std::path::Path;

const OFF: &str = "The Orchestrator is off. Turn it on in Settings.";
const LOADING: &str = "The Orchestrator is still reading its saved work. Try again.";

pub(super) fn carry_out(app: &mut App, action: Action) -> Task<Msg> {
    match try_out(app, action) {
        Ok(task) => task,
        Err(error) => {
            app.status = error;
            Task::none()
        }
    }
}

pub(super) fn try_out(app: &mut App, action: Action) -> Result<Task<Msg>, String> {
    let now = now_ms();
    let none = Ok(Task::none());
    match action {
        Action::Start(setup) => start(app, &setup),
        Action::Approve { run, revision } => {
            let held = run_of(app, &run).ok_or(GONE)?;
            if plan::revision(&held) != revision {
                return Err(
                    "The plan changed since you read it. Read it again, then agree.".into(),
                );
            }
            put(app, flow::approve(&held, night(now), now)?);
            if app.status == super::PLAN_READY {
                app.status.clear();
            }
            tell(
                app,
                &run,
                None,
                "The person agreed to the plan. Dawsha starts the tasks. You do not need to start them.",
            );
            Ok(advance(app, &run))
        }
        Action::SetAgent { run, task, agent } => {
            let held = run_of(app, &run).ok_or(GONE)?;
            let next = flow::set_agent(&held, &task, &agent)?;
            let other = held.task(&task).is_some_and(|t| t.agent != agent);
            if other {
                end_session(app, &run, Some(&task));
            }
            put(app, next);
            Ok(advance(app, &run))
        }
        Action::Tell { run, text } => {
            let text = text.trim();
            if text.is_empty() {
                return none;
            }
            if text.starts_with('/') {
                return Err("Commands that start with / are not sent. Say it in words.".into());
            }
            if tell(app, &run, None, text) {
                return none;
            }
            let held = run_of(app, &run).ok_or(GONE)?;
            if !held.is_open() {
                return Err("This work has ended.".into());
            }
            Ok(launch::start_planner(app, &run, Some(text.to_string())))
        }
        Action::Answer {
            run,
            question,
            answer,
            allowed,
            remember,
        } => {
            let held = run_of(app, &run).ok_or(GONE)?;
            let next =
                questions::answer(&held, &question, &answer, allowed, AnsweredBy::Person, now)?;
            put(app, next);
            if app.status == super::ASKS_YOU {
                app.status.clear();
            }
            tools::deliver(app, &run, &question);
            let task = advance(app, &run);
            let asked = held.questions.iter().find(|q| q.id == question);
            if let (true, Some(asked)) = (remember, asked) {
                // The answer is given whether or not the rule fits.
                let rule = dawsha_orchestrator::rules::learnt(&asked.text, &answer);
                if let Err(error) = add_rule(app, &held.project, &rule) {
                    app.status = error;
                }
            }
            Ok(task)
        }
        Action::Pause { run } => {
            change(app, &run, flow::pause);
            none
        }
        Action::Resume { run } => resume(app, &run),
        Action::StopTask { run, task } => {
            let held = run_of(app, &run).ok_or(GONE)?;
            put(app, flow::stop_task(&held, &task, now)?);
            end_session(app, &run, Some(&task));
            tools::release(app, &run, Some(&task));
            tell(
                app,
                &run,
                None,
                &format!("The person stopped the task {task}."),
            );
            Ok(advance(app, &run))
        }
        Action::Retry { run, task } => {
            let held = run_of(app, &run).ok_or(GONE)?;
            let next = flow::retry(&held, &task)?;
            end_session(app, &run, Some(&task));
            put(app, next);
            Ok(advance(app, &run))
        }
        Action::Stop { run } => {
            let held = run_of(app, &run).ok_or(GONE)?;
            tools::release(app, &run, None);
            let sessions: Vec<Option<&str>> = std::iter::once(None)
                .chain(held.tasks.iter().map(|t| Some(t.id.as_str())))
                .collect();
            for task in sessions {
                end_session(app, &run, task);
            }
            app.orchestrator
                .engine
                .reviews
                .retain(|(of, _), _| *of != run);
            factory::forget_run(app, &run);
            put(app, flow::stop(&held, now));
            none
        }
        Action::Dismiss { run } => dismiss(app, &run),
        Action::Weed { run, weed, keep } => weeding::decide(app, &run, &weed, keep),
        Action::AddRule { project, text } => {
            add_rule(app, &project, &text)?;
            none
        }
        Action::RemoveRule { project, text } => {
            let next = app.orchestrator.rules.removed(&project, &text);
            keep_rules(app, next);
            none
        }
    }
}

const GONE: &str = "That work is no longer on the list.";

fn keep_rules(app: &mut App, rules: dawsha_orchestrator::rules::Rules) {
    app.orchestrator.rules = rules;
    if let Some(saver) = &app.orchestrator.engine.saver {
        saver.rules(app.orchestrator.rules.clone());
    }
}

pub(super) fn add_rule(app: &mut App, project: &str, text: &str) -> Result<(), String> {
    let next = app.orchestrator.rules.added(project, text)?;
    keep_rules(app, next);
    Ok(())
}

fn start(app: &mut App, setup: &Setup) -> Result<Task<Msg>, String> {
    if !app.settings.orchestrator.enabled {
        return Err(OFF.into());
    }
    if app.orchestrator.engine.saver.is_none() {
        return Err(LOADING.into());
    }
    let wanted = dawsha_orchestrator::rules::key(&setup.project);
    let known = crate::app::sidebar::projects(app)
        .iter()
        .any(|p| dawsha_orchestrator::rules::key(&p.folder) == wanted);
    if !known || !is_local(Path::new(&setup.project)) {
        return Err(crate::system_words::on(
            "Choose one of your projects on this PC.",
            "Choose one of your projects on this Mac.",
        )
        .into());
    }
    if app.orchestrator.has_open_run(&setup.project) {
        return Err(super::state::BUSY.into());
    }
    let id = dawsha_orchestrator::store::new_id();
    // A step whose tool the person turned off is not taken; clean-ups are for a run of the night only.
    let on = |tool: &str| app.settings.orchestrator.tool_on(tool);
    let steps = dawsha_orchestrator::factory::Steps {
        try_it: setup.steps.try_it && on("tried"),
        break_it: setup.steps.break_it && on("found"),
        weed: setup.steps.weed && on("weed") && setup.when == dawsha_orchestrator::When::Tonight,
    };
    let setup = &Setup {
        steps,
        ..setup.clone()
    };
    let run = flow::new_run(setup, &id, &git::branch_of(&setup.goal), now_ms())?;
    put(app, run);
    crate::app::factory::started(app, &id);
    Ok(launch::start_planner(app, &id, None))
}

/// Carry on: a paused run goes on, and a lost Orchestrator session is started again.
fn resume(app: &mut App, id: &str) -> Result<Task<Msg>, String> {
    if !app.settings.orchestrator.enabled {
        return Err(OFF.into());
    }
    let held = run_of(app, id).ok_or(GONE)?;
    if !held.is_open() {
        return Err("This work has ended.".into());
    }
    let now = now_ms();
    let next = match (held.state, held.tasks.is_empty()) {
        (RunState::Paused, true) => dawsha_orchestrator::Run {
            state: RunState::Planning,
            ..(*held).clone()
        },
        // A plan the person has not agreed to yet goes back to waiting for that.
        (RunState::Paused, false)
            if held
                .tasks
                .iter()
                .all(|t| t.state == TaskState::Waiting && !plan::started(t))
                && held.started.is_none() =>
        {
            dawsha_orchestrator::Run {
                state: RunState::NeedsApproval,
                ..(*held).clone()
            }
        }
        _ => flow::resume(&held, night(now), now),
    };
    put(app, next);
    let planner = if open_session(app, id, None).is_none() {
        launch::start_planner(app, id, None)
    } else {
        Task::none()
    };
    Ok(Task::batch([planner, advance(app, id)]))
}

/// Takes an ended run off the list. Its branches and task worktrees stay.
fn dismiss(app: &mut App, id: &str) -> Result<Task<Msg>, String> {
    let held = run_of(app, id).ok_or(GONE)?;
    if held.is_open() {
        return Err("Stop the work before taking it off the list.".into());
    }
    let collect = launch::collect_folder(app, id);
    let store = app.orchestrator.engine.saver.as_ref();
    let store = store.map(|saver| saver.store.folder().to_path_buf());
    app.orchestrator.take(id);
    factory::forget_run(app, id);
    if let Some(saver) = &app.orchestrator.engine.saver {
        saver.remove(id);
    }
    let (project, id) = (held.project.clone(), id.to_string());
    Ok(crate::work::perform(
        async move {
            // Its pictures go with it.
            let shots =
                store.and_then(|store| dawsha_orchestrator::store::remove_shots(&store, &id).err());
            let folder = collect.and_then(|c| git::remove_collecting(&project, &c).err());
            folder.or(shots)
        },
        |error| Msg::Orchestrator(super::OrchestratorMsg::Removed(error)),
    ))
}
