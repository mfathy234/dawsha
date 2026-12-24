//! Opening the "when done" dialog, and what Save does.

use super::{index_of, msg, set_rule, RuleDialog, RuleMsg, NETWORK};
use crate::app::{turns, App, Msg};
use crate::when_done::{DoneRule, RulePass, RULE_TRIES_DEFAULT, RULE_TRIES_MAX};
use dawsha_core::ids::SessionId;
use dawsha_core::local_path::is_local;
use dawsha_turns::checks::MAX_CHECKS;
use iced::Task;
use std::path::Path;

pub(super) fn open(app: &mut App, session: SessionId) -> Task<Msg> {
    app.sidebar.menu = None;
    let Some(index) = index_of(app, session) else {
        app.status = "That session is gone.".into();
        return Task::none();
    };
    let title = app.panes[index].name.clone();
    let rule = app.panes[index].mine.rule.clone();
    open_rule(app, session, title, rule)
}

fn open_rule(
    app: &mut App,
    session: SessionId,
    title: String,
    rule: Option<DoneRule>,
) -> Task<Msg> {
    let folder = index_of(app, session)
        .and_then(|index| app.panes[index].launch.as_ref())
        .map(|launch| launch.cwd.clone())
        .unwrap_or_default();
    if folder.is_empty() {
        app.status = "That session is gone.".into();
        return Task::none();
    }
    if !is_local(Path::new(&folder)) {
        app.status = NETWORK.into();
        return Task::none();
    }
    let picked = match &rule {
        Some(rule) => rule.command_ids.clone(),
        None => turns::checks::config_of(app, session)
            .map(|config| config.command_ids.clone())
            .unwrap_or_default(),
    };
    app.when_done.dialog = Some(RuleDialog {
        session,
        title,
        commands: None,
        picked: picked.into_iter().collect(),
        tries: rule
            .as_ref()
            .map_or(RULE_TRIES_DEFAULT, |rule| rule.tries)
            .to_string(),
        on_pass: rule.as_ref().map_or_else(RulePass::default, |r| r.on_pass),
        existing: rule.is_some(),
    });
    let saved = app.settings.run_commands.clone();
    crate::work::perform(
        async move {
            turns::checks::commands_of(&folder, &saved).map(|all| {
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
        move |result| msg(RuleMsg::CommandsRead(session, result)),
    )
}

pub(super) fn save_rule(app: &mut App) {
    let Some(RuleDialog {
        session,
        title,
        commands,
        picked,
        tries,
        on_pass,
        ..
    }) = app.when_done.dialog.take()
    else {
        return;
    };
    let command_ids: Vec<String> = commands
        .into_iter()
        .flatten()
        .map(|(id, _)| id)
        .filter(|id| picked.contains(id))
        .collect();
    let tries = tries
        .parse::<u32>()
        .ok()
        .filter(|tries| *tries > 0)
        .unwrap_or(RULE_TRIES_DEFAULT)
        .min(RULE_TRIES_MAX);
    let rule = (!command_ids.is_empty()).then_some(DoneRule {
        command_ids,
        tries,
        on_pass,
    });
    let on = rule.is_some();
    set_rule(app, session, rule);
    if on {
        app.status = format!("“{title}” will run its checks when it is done.");
    }
}

pub(super) fn commands_read(
    app: &mut App,
    asked: SessionId,
    result: Result<Vec<(String, String)>, String>,
) {
    let Some(RuleDialog {
        session, commands, ..
    }) = app.when_done.dialog.as_mut()
    else {
        return;
    };
    if *session != asked {
        return;
    }
    match result {
        Ok(found) => *commands = Some(found),
        Err(error) => {
            app.when_done.dialog = None;
            app.status = error;
        }
    }
}

pub(super) fn pick(app: &mut App, id: String, on: bool) {
    let Some(RuleDialog { picked, .. }) = app.when_done.dialog.as_mut() else {
        return;
    };
    if !on {
        picked.remove(&id);
    } else if picked.len() >= MAX_CHECKS {
        app.status = format!("Pick at most {MAX_CHECKS} commands.");
    } else {
        picked.insert(id);
    }
}
