//! Choosing a project's checks, running them after a reply and sending the failures back.

use super::*;

/// The id of the project a session belongs to; checks are chosen per project.
pub(super) fn project_of(app: &App, session: SessionId) -> Option<String> {
    let pane = position(app, session)?;
    sidebar::sessions(app)
        .into_iter()
        .find(|entry| entry.pane == pane)
        .map(|entry| entry.project)
        .filter(|project| !project.is_empty())
}

pub(in crate::app) fn config_of(app: &App, session: SessionId) -> Option<&TurnChecksConfig> {
    app.settings.turn_checks.get(&project_of(app, session)?)
}

/// The folder's commands as they run today: the detected ones, with the person's own taking over their ids.
pub(in crate::app) fn commands_of(
    folder: &str,
    saved: &[RunOverride],
) -> Result<Vec<RunCommand>, String> {
    let detected = discover_run_commands(Path::new(folder), &DiscoveryOptions::default())
        .map_err(|error| error.to_string())?;
    let mut all = detected.commands;
    for found in crate::check_finder::find_checks(Path::new(folder), &all) {
        if !all.iter().any(|command| command.id == found.command.id) {
            all.push(found.command);
        }
    }
    let same = |other: &str| {
        other
            .replace('\\', "/")
            .eq_ignore_ascii_case(&folder.replace('\\', "/"))
    };
    for item in saved
        .iter()
        .filter(|entry| same(&entry.folder))
        .flat_map(|entry| &entry.commands)
    {
        all.retain(|command| command.id != item.id);
        all.push(RunCommand {
            framework: None,
            id: item.id.clone(),
            name: item.name.clone(),
            cwd: item.cwd.clone(),
            source: "Local override".into(),
            display: item.shell_command.clone(),
            executable: None,
            args: None,
            shell_command: Some(item.shell_command.clone()),
        });
    }
    Ok(all)
}

pub(in crate::app) fn planned(
    folder: &str,
    saved: &[RunOverride],
    ids: &[String],
) -> Result<Vec<PlannedCheck>, String> {
    let all = commands_of(folder, saved)?;
    let root = std::fs::canonicalize(folder).map_err(|error| error.to_string())?;
    let root = dawsha_services::run_paths::plain_path(root);
    let checks = ids.iter().take(MAX_CHECKS).filter_map(|id| {
        let command = all.iter().find(|command| &command.id == id)?;
        let cwd: PathBuf = run_path(&root, &command.cwd, true).ok()?;
        let launch = prepare_run_command(command)
            .map(|spec| match spec.shell {
                Some(_) => Launch::Shell { command: spec.file },
                None => Launch::Program {
                    file: spec.file,
                    args: spec.args,
                },
            })
            .map_err(|error| error.to_string());
        Some(PlannedCheck {
            command_id: command.id.clone(),
            display: command.display.clone(),
            cwd,
            launch,
        })
    });
    Ok(checks.collect())
}

/// Reads the folder's chosen commands, when it has any, to run them after a reply.
pub(super) fn plan_checks(app: &mut App, key: CardKey) -> Task<Msg> {
    let Some(folder) = folder_of(app, key.0) else {
        return Task::none();
    };
    let Some(config) = config_of(app, key.0) else {
        return Task::none();
    };
    let ids = config.command_ids.clone();
    let saved = app.settings.run_commands.clone();
    crate::work::perform(
        async move { planned(&folder, &saved, &ids) },
        move |result| msg(TurnMsg::ChecksRead(key.clone(), result)),
    )
}

pub(in crate::app) fn new_runner() -> Runner {
    let (sender, updates) = std::sync::mpsc::channel::<CheckRunUpdate>();
    let sender = Mutex::new(sender);
    Runner {
        runner: Arc::new(TurnChecksRunner::new(Arc::new(move |update| {
            if let Ok(sender) = sender.lock() {
                // The window has closed when nothing receives.
                let _ = sender.send(update);
            }
        }))),
        updates,
    }
}

pub(super) fn runner(app: &mut App) -> Arc<TurnChecksRunner> {
    Arc::clone(&app.turns.runner.get_or_insert_with(new_runner).runner)
}

pub(super) fn stop_watched(app: &mut App) {
    if let (Some(session), Some(held)) = (app.turns.watched.session, app.turns.runner.as_ref()) {
        held.runner.stop(&session.0.to_string());
    }
}

pub(super) fn checks_read(
    app: &mut App,
    key: CardKey,
    result: Result<Vec<PlannedCheck>, String>,
) -> Task<Msg> {
    if app.turns.watched.session != Some(key.0) {
        return Task::none();
    }
    let started = result.and_then(|planned| runner(app).start(&key.0 .0.to_string(), planned));
    match started {
        Ok(run) => {
            app.turns.latest_checks.insert(key.0, key.clone());
            app.turns.cards.entry(key).or_default().checks = Some(Checks {
                run,
                ..Checks::default()
            });
        }
        Err(error) => app.status = error,
    }
    Task::none()
}

/// The reply whose checks "Run again" runs: the session's latest one, when its project has checks chosen and its
/// log is the one being read.
pub fn rerun_key(app: &App, session: SessionId) -> Option<CardKey> {
    if app.turns.watched.session != Some(session) {
        return None;
    }
    config_of(app, session)?;
    let part = app
        .chat
        .stretches
        .last()
        .filter(|s| s.session == session)?
        .part;
    let last = app.turns.summaries.get(&(session, part))?.last()?;
    Some((session, last.key.clone()))
}

/// True when every check of a run has passed or failed.
pub fn finished(checks: &Checks) -> bool {
    dawsha_turns::checks::checks_finished(&checks.results)
}

/// Takes the progress of running checks. Cheap when nothing runs.
pub(in crate::app) fn tick(app: &mut App) -> Task<Msg> {
    let offer = super::found::look(app);
    let Some(held) = app.turns.runner.as_ref() else {
        return offer;
    };
    let updates: Vec<CheckRunUpdate> = held.updates.try_iter().collect();
    let mut tasks = vec![offer];
    let mut timed = Vec::new();
    for update in updates {
        let found = app.turns.cards.iter_mut().find(|(_, card)| {
            card.checks
                .as_ref()
                .is_some_and(|checks| checks.run == update.run_id)
        });
        let Some((key, card)) = found else {
            continue;
        };
        let key = key.clone();
        let Some(checks) = card.checks.as_mut() else {
            continue;
        };
        checks.results = update.results;
        if !update.done || !finished(checks) {
            continue;
        }
        timed.push((key.0, checks.results.clone()));
        let first = checks
            .results
            .iter()
            .find(|result| result.status == CheckStatus::Failed);
        if let Some(first) = first.map(|result| result.display.clone()) {
            crate::app::away_card::check_failed(app, key.0, &first);
        }
        let Some((_, card)) = app.turns.cards.iter().find(|(held, _)| **held == key) else {
            continue;
        };
        let failed = card
            .checks
            .iter()
            .flat_map(|checks| &checks.results)
            .filter(|result| result.status == CheckStatus::Failed)
            .count();
        if key.1 == AGENT_RUN {
            continue;
        }
        if failed == 0 {
            app.turns.streak = 0;
            continue;
        }
        let config = config_of(app, key.0);
        if should_auto_send(config, failed, app.turns.streak) {
            app.turns.streak += 1;
            tasks.push(send_failures(app, &key));
        }
    }
    if !timed.is_empty() {
        crate::app::orch_inbox::changed(app);
    }
    for (session, results) in timed {
        let failed = results.iter().filter(|r| r.status == CheckStatus::Failed);
        crate::app::news::checks_failed(app, session, failed.count());
        tasks.push(crate::app::slow::note_checks(app, session, &results));
    }
    Task::batch(tasks)
}

/// The card of a run the agent asked for itself; its failures are read with the tool, never typed at the agent.
const AGENT_RUN: &str = "agent-run";

/// Reads the picked checks for a run the session's own agent asked for. The answer goes out once it has started.
pub(in crate::app) fn agent_checks(
    app: &App,
    session: SessionId,
    reply: &std::sync::mpsc::Sender<dawsha_cli::Reply>,
) -> Result<Task<Msg>, String> {
    let folder = folder_of(app, session).ok_or("Checks cannot run in this folder.")?;
    let config = config_of(app, session).ok_or(
        "No checks are picked for this project. The person picks them from the project's menu in Dawsha.",
    )?;
    if running(app, session) {
        return Err("Checks are already running. Read them with checks_get.".into());
    }
    let ids = config.command_ids.clone();
    let saved = app.settings.run_commands.clone();
    let reply = reply.clone();
    Ok(crate::work::perform(
        async move { planned(&folder, &saved, &ids) },
        move |result| {
            Msg::SessionTools(crate::app::session_tools::SessionToolMsg::Planned(
                session,
                result,
                reply.clone(),
            ))
        },
    ))
}

fn running(app: &App, session: SessionId) -> bool {
    app.turns
        .cards
        .iter()
        .filter(|(key, _)| key.0 == session)
        .filter_map(|(_, card)| card.checks.as_ref())
        .any(|checks| !finished(checks))
}

/// Starts the checks an agent asked for, unless its pane is gone or others began meanwhile.
pub(in crate::app) fn start_agent_checks(
    app: &mut App,
    session: SessionId,
    planned: Vec<PlannedCheck>,
) -> Result<(), String> {
    if position(app, session).is_none() {
        return Err("This session has closed.".into());
    }
    if running(app, session) {
        return Err("Checks are already running. Read them with checks_get.".into());
    }
    let run = runner(app).start(&session.0.to_string(), planned)?;
    let key = (session, AGENT_RUN.to_string());
    app.turns.latest_checks.insert(session, key.clone());
    app.turns.cards.entry(key).or_default().checks = Some(Checks {
        run,
        ..Checks::default()
    });
    Ok(())
}

pub(super) fn send_failures(app: &mut App, key: &CardKey) -> Task<Msg> {
    let Some(results) = app
        .turns
        .cards
        .get(key)
        .and_then(|card| card.checks.as_ref())
        .map(|checks| checks.results.clone())
    else {
        return Task::none();
    };
    let message = failure_message(&results);
    let name = position(app, key.0).map_or("The agent", |index| app.panes[index].kind.label());
    let Some(task) = say(app, key.0, &message) else {
        app.status = format!("{name} cannot take a message right now.");
        return Task::none();
    };
    if let Some(checks) = app
        .turns
        .cards
        .get_mut(key)
        .and_then(|card| card.checks.as_mut())
    {
        checks.sent = true;
    }
    task
}

/// Opens the dialog that picks the checks of a project.
pub(super) fn pick(app: &mut App, id: String) -> Task<Msg> {
    let found = sidebar::projects(app)
        .into_iter()
        .find(|item| item.id == id);
    let Some(project) = found else {
        return Task::none();
    };
    let folder = project.folder;
    if !is_local(Path::new(&folder)) {
        app.status = "Checks cannot run in a network folder.".into();
        return Task::none();
    }
    let held = app.settings.turn_checks.get(&id);
    app.turns.picker = Some(Picker {
        project: id,
        name: project.name,
        folder: folder.clone(),
        commands: None,
        picked: held
            .map(|config| config.command_ids.iter().cloned().collect())
            .unwrap_or_default(),
        auto_send: held.is_some_and(|config| config.auto_send),
    });
    let saved = app.settings.run_commands.clone();
    let read = folder.clone();
    crate::work::perform(
        async move {
            commands_of(&read, &saved).map(|all| {
                all.into_iter()
                    .map(|command| {
                        let words = if command.display.is_empty() {
                            command.name
                        } else {
                            command.display
                        };
                        (command.id, words)
                    })
                    .collect()
            })
        },
        move |result| msg(TurnMsg::PickRead(folder.clone(), result)),
    )
}

pub(super) fn pick_read(
    app: &mut App,
    folder: String,
    result: Result<Vec<(String, String)>, String>,
) {
    let Some(picker) = app.turns.picker.as_mut().filter(|p| p.folder == folder) else {
        return;
    };
    match result {
        Ok(commands) => picker.commands = Some(commands),
        Err(error) => {
            app.turns.picker = None;
            app.status = error;
        }
    }
}

pub(super) fn pick_toggle(app: &mut App, id: String, on: bool) {
    let Some(picker) = app.turns.picker.as_mut() else {
        return;
    };
    if !on {
        picker.picked.remove(&id);
    } else if picker.picked.len() >= MAX_CHECKS {
        app.status = format!("Pick at most {MAX_CHECKS} checks.");
    } else {
        picker.picked.insert(id);
    }
}

pub(super) fn pick_save(app: &mut App) {
    let Some(picker) = app.turns.picker.take() else {
        return;
    };
    let ordered: Vec<String> = picker
        .commands
        .iter()
        .flatten()
        .map(|(id, _)| id.clone())
        .filter(|id| picker.picked.contains(id))
        .collect();
    let name = picker.name.clone();
    app.status = if ordered.is_empty() {
        format!("No checks after replies in {name}.")
    } else {
        format!("Checks will run after replies in {name}.")
    };
    change_settings(app, move |settings| {
        if ordered.is_empty() {
            settings.turn_checks.remove(&picker.project);
        } else {
            settings.turn_checks.insert(
                picker.project.clone(),
                TurnChecksConfig {
                    command_ids: ordered.clone(),
                    auto_send: picker.auto_send,
                },
            );
        }
    });
}
