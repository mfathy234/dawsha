//! What the pull request menu does: Fix CI, merge when green and its command, and tidy up, each with its consent.

use super::pr_watch::{folder_of, merge_command_of, project_key, send, STILL_READING};
use super::{prefs::change_settings, App};
use crate::pr_watch_ui::{self as pw, Armed, CommandEdit, TidyAsk};
use crate::settings::MERGE_COMMAND_MAX;
use dawsha_devops::pr::parse_merge_command;

pub(super) fn open_in_browser(app: &mut App, key: &str) {
    let Some(url) = app.pr_watch.states.get(key).map(|state| state.url.clone()) else {
        return;
    };
    if let Err(error) = crate::external::open_web_url(&url) {
        app.status = error;
    }
}

pub(super) fn toggle_fix_auto(app: &mut App, key: &str) {
    if app.pr_watch.fix_auto.remove(key).is_none() {
        app.pr_watch.fix_auto.insert(key.to_string(), String::new());
    }
}

pub(super) fn edit_command(app: &mut App, key: &str) {
    let Some(folder) = folder_of(app, key) else {
        app.status = "That session is gone.".to_string();
        return;
    };
    let Some(project) = project_key(app, &folder) else {
        app.status = STILL_READING.to_string();
        return;
    };
    let Some(number) = app.pr_watch.states.get(key).map(|state| state.number) else {
        return;
    };
    app.pr_watch.command_edit = Some(CommandEdit {
        key: key.to_string(),
        project,
        number,
        text: merge_command_of(app, &folder),
        error: None,
    });
}

/// Saves the merge command. A changed command has to be agreed to again, so the project's consent is taken back.
pub(super) fn save_command(app: &mut App) {
    let Some(edit) = app.pr_watch.command_edit.as_mut() else {
        return;
    };
    let command = edit.text.split_whitespace().collect::<Vec<_>>().join(" ");
    let problem = if command.len() > MERGE_COMMAND_MAX {
        Some("That is too long.".to_string())
    } else {
        parse_merge_command(&command, edit.number, "").err()
    };
    if problem.is_some() {
        edit.error = problem;
        return;
    }
    let project = edit.project.clone();
    app.pr_watch.command_edit = None;
    app.pr_watch.armed.retain(|_, armed| {
        app.pr_watch
            .projects
            .get(&armed.folder)
            .is_none_or(|key| !crate::recent::same(key, &project))
    });
    change_settings(app, |settings| {
        settings.merge_confirmed.remove(&project);
        if command.is_empty() || command == pw::MERGE_COMMAND {
            settings.merge_commands.remove(&project);
        } else {
            settings.merge_commands.insert(project, command);
        }
    });
}

pub(super) fn ask_tidy(app: &mut App, key: &str) {
    let Some(folder) = folder_of(app, key) else {
        app.status = "That session is gone.".to_string();
        return;
    };
    let Some(project) = project_key(app, &folder) else {
        app.status = STILL_READING.to_string();
        return;
    };
    let Some(state) = app.pr_watch.states.get(key) else {
        return;
    };
    if state.provider.as_deref() == Some("azure") {
        return;
    }
    app.pr_watch.tidy_ask = Some(TidyAsk {
        key: key.to_string(),
        folder: project,
        number: state.number,
        title: state.title.clone(),
    });
}

pub(super) fn confirm_tidy(app: &mut App) {
    let Some(ask) = app.pr_watch.tidy_ask.take() else {
        return;
    };
    let project = folder_of(app, &ask.key).and_then(|folder| project_key(app, &folder));
    let still_current = project.as_deref() == Some(ask.folder.as_str())
        && app.pr_watch.states.get(&ask.key).is_some_and(|state| {
            state.number == ask.number && state.provider.as_deref() != Some("azure")
        });
    if !still_current {
        app.status = "That pull request changed before tidy was enabled.".to_string();
        return;
    }
    change_settings(app, |settings| {
        settings.tidy_up.insert(ask.folder);
    });
}

pub(super) fn fix(app: &mut App, key: &str) {
    let Some(folder) = folder_of(app, key) else {
        app.status = "That session is gone.".to_string();
        return;
    };
    if pw::fix_failed(app.pr_watch.states.get(key)).is_none() {
        app.status = "No check is failing on this pull request.".to_string();
        return;
    }
    if let Some(command) = pw::fix_command(&mut app.pr_watch, key, &folder) {
        send(app, command);
    }
}

pub(super) fn ask_merge(app: &mut App, key: &str) {
    let Some(folder) = folder_of(app, key) else {
        app.status = "That session is gone.".to_string();
        return;
    };
    let Some(project) = project_key(app, &folder) else {
        app.status = STILL_READING.to_string();
        return;
    };
    let command = merge_command_of(app, &folder);
    let Some(state) = app
        .pr_watch
        .states
        .get(key)
        .filter(|state| pw::can_merge(Some(state)))
    else {
        return;
    };
    let number = state.number;
    if pw::has_project(&app.settings.merge_confirmed, &project) {
        arm(app, key, &folder, number);
        return;
    }
    let mut ask = pw::merge_ask(key, &folder, state);
    ask.body = ask.body.replace(
        &pw::MERGE_COMMAND.replace("<n>", &number.to_string()),
        &command.replace("<n>", &number.to_string()),
    );
    app.pr_watch.ask = Some(ask);
}

/// Remembers that the person agreed to merge-when-green for this project, so it is not asked again, then arms the merge.
pub(super) fn confirm_merge(app: &mut App) {
    let Some(ask) = app.pr_watch.ask.take() else {
        return;
    };
    if let Some(project) = project_key(app, &ask.folder) {
        change_settings(app, |settings| {
            settings.merge_confirmed.insert(project);
        });
    }
    arm(app, &ask.key, &ask.folder, ask.number);
}

fn arm(app: &mut App, key: &str, folder: &str, number: u64) {
    app.status = format!("Dawsha will merge PR #{number} once its checks pass.");
    app.pr_watch.armed.insert(
        key.to_string(),
        Armed {
            key: key.to_string(),
            folder: folder.to_string(),
            number,
        },
    );
}
