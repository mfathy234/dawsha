//! Tidy-up after a pull request is merged or closed: check without changing anything, end the session, wait for its process
//! to exit, check again and only then remove the worktree. Whatever cannot be done safely keeps both.

use std::time::{Duration, Instant};

use iced::Task;

use super::pr_watch::{key_of, project_key, refusal_of};
use super::{App, Msg};
use crate::pr_tidy::{self as git, inside, TidyPlan};
use crate::pr_watch_ui::{has_project, PrWatchMsg, Tidy};
use crate::settings::TIDY_NOTES_MAX;
use dawsha_core::message::Message;
use dawsha_status::rules::RuleState;

/// How long a session is given to exit before its tidy is given up.
const EXIT_LIMIT: Duration = Duration::from_secs(20);

fn index_of(app: &App, key: &str) -> Option<usize> {
    app.panes
        .iter()
        .position(|pane| key_of(pane.snapshot.session) == key)
}

fn verb(merged: bool) -> &'static str {
    if merged {
        "merged"
    } else {
        "closed"
    }
}

fn folder_of_pane(app: &App, index: usize) -> Option<String> {
    let folder = &app.panes.get(index)?.launch.as_ref()?.cwd;
    (!folder.is_empty()).then(|| folder.clone())
}

/// Finishes the sessions that exited, gives up on those that did not, and starts the check for each ended pull request.
pub(super) fn due(app: &mut App) -> Task<Msg> {
    let exited = std::mem::take(&mut app.pr_watch.exited);
    let mut tasks: Vec<Task<Msg>> = exited.iter().map(|key| finish(app, key)).collect();
    give_up(app);
    let ready: Vec<(String, u64, bool, String, String)> = app
        .pr_watch
        .states
        .iter()
        .filter_map(|(key, state)| {
            let ended = matches!(state.phase.as_str(), "merged" | "closed");
            let tried = app
                .pr_watch
                .tidy_tried
                .contains(&(key.clone(), state.number));
            if !ended || tried || app.pr_watch.tidying.contains_key(key) {
                return None;
            }
            let index = index_of(app, key)?;
            let busy = app.panes[index].activity == Some(RuleState::Working);
            let folder = folder_of_pane(app, index)?;
            let project = project_key(app, &folder)?;
            (!busy && has_project(&app.settings.tidy_up, &project)).then(|| {
                (
                    key.clone(),
                    state.number,
                    state.phase == "merged",
                    folder,
                    state.head_sha.clone(),
                )
            })
        })
        .collect();
    for (key, number, merged, folder, head) in ready {
        let strict = !app.pr_watch.seen_open.contains(&(key.clone(), number));
        app.pr_watch.tidy_tried.insert((key.clone(), number));
        app.pr_watch.tidying.insert(
            key.clone(),
            Tidy {
                number,
                merged,
                ending: None,
            },
        );
        tasks.push(crate::work::perform(
            async move { git::check(&folder, &head, strict) },
            move |result| {
                Msg::PrWatch(PrWatchMsg::TidyChecked {
                    key: key.clone(),
                    number,
                    result,
                })
            },
        ));
    }
    Task::batch(tasks)
}

/// Why the session and its worktree must be kept, looking at the window as it is now.
fn keep_reason(app: &App, key: &str, number: u64, plan: &TidyPlan) -> Option<String> {
    let Some(index) = index_of(app, key) else {
        return Some("that session is gone".to_string());
    };
    let pane = &app.panes[index];
    let Some(folder) = folder_of_pane(app, index) else {
        return Some("its folder is not known".to_string());
    };
    let enabled = project_key(app, &folder)
        .is_some_and(|project| has_project(&app.settings.tidy_up, &project));
    if !enabled {
        return Some("tidy up was turned off".to_string());
    }
    let same = app.pr_watch.states.get(key).is_some_and(|state| {
        state.number == number && matches!(state.phase.as_str(), "merged" | "closed")
    });
    if !same {
        return Some("its pull request changed".to_string());
    }
    if pane.activity == Some(RuleState::Working) {
        return Some("its agent is working".to_string());
    }
    if !pane.ended() {
        if let Some(refusal) = refusal_of(pane) {
            return Some(refusal);
        }
    }
    if typed_into(app, index) {
        return Some("a message to it is half typed".to_string());
    }
    worktree_in_use(app, key, plan)
}

fn typed_into(app: &App, index: usize) -> bool {
    let session = app.panes[index].snapshot.session;
    app.pr_watch.typed.contains(&session)
        || (app.chat.active_session() == Some(session) && !app.chat.draft.trim().is_empty())
        || app
            .mini
            .drafts
            .get(&session)
            .is_some_and(|draft| !draft.trim().is_empty())
}

/// Whether another session or an unsaved file sits inside the worktree that would be removed.
fn worktree_in_use(app: &App, key: &str, plan: &TidyPlan) -> Option<String> {
    let tree = plan.worktree.as_deref()?;
    let shared = app.panes.iter().any(|other| {
        key_of(other.snapshot.session) != key
            && !other.ended()
            && other
                .launch
                .as_ref()
                .is_some_and(|launch| inside(&launch.cwd, tree))
    });
    if shared {
        return Some("another session is using its worktree".to_string());
    }
    app.files
        .dirty_files()
        .iter()
        .any(|file| inside(file, tree))
        .then(|| "a file in its worktree has unsaved edits".to_string())
}

/// The dry run finished: keep everything, or end the session and wait for it to exit.
pub(super) fn checked(app: &mut App, key: &str, number: u64, result: Result<TidyPlan, String>) {
    let waiting = app
        .pr_watch
        .tidying
        .get(key)
        .is_some_and(|tidy| tidy.number == number && tidy.ending.is_none());
    if !waiting {
        return;
    }
    let Some(index) = index_of(app, key) else {
        app.pr_watch.tidying.remove(key);
        return;
    };
    let name = app.panes[index].name.clone();
    let reason = match &result {
        Ok(plan) => keep_reason(app, key, number, plan),
        Err(error) => Some(error.clone()),
    };
    let (Ok(plan), None) = (result, reason.clone()) else {
        app.pr_watch.tidying.remove(key);
        app.status = format!("Kept {name}: {}", reason.unwrap_or_default());
        return;
    };
    let session = app.panes[index].snapshot.session;
    let ended = app.panes[index].ended();
    if let Some(tidy) = app.pr_watch.tidying.get_mut(key) {
        tidy.ending = Some((Instant::now(), plan));
    }
    if ended {
        app.pr_watch.exited.insert(key.to_string());
    } else {
        app.send(Message::Kill { session });
    }
}

fn give_up(app: &mut App) {
    let late: Vec<String> = app
        .pr_watch
        .tidying
        .iter()
        .filter(|(_, tidy)| {
            tidy.ending
                .as_ref()
                .is_some_and(|(since, _)| since.elapsed() >= EXIT_LIMIT)
        })
        .map(|(key, _)| key.clone())
        .collect();
    for key in late {
        app.pr_watch.tidying.remove(&key);
        app.status = "The session did not end, so its worktree stays.".to_string();
    }
}

/// The session's process has exited: close the pane, look again and remove the worktree.
fn finish(app: &mut App, key: &str) -> Task<Msg> {
    let Some(tidy) = app.pr_watch.tidying.remove(key) else {
        return Task::none();
    };
    let Some((_, plan)) = tidy.ending else {
        app.pr_watch.tidying.insert(key.to_string(), tidy);
        return Task::none();
    };
    let (number, merged) = (tidy.number, tidy.merged);
    let kept = worktree_in_use(app, key, &plan);
    let name = match index_of(app, key) {
        Some(index) => {
            let name = app.panes[index].name.clone();
            keep_note(app, index, number, merged);
            super::panes::remove_pane(app, index);
            name
        }
        None => "The session".to_string(),
    };
    if let Some(reason) = kept {
        app.status = format!("Closed {name}, but its worktree stays: {reason}");
        return Task::none();
    }
    crate::work::perform(async move { git::remove(&plan) }, move |result| {
        Msg::PrWatch(PrWatchMsg::TidyRemoved {
            name: name.clone(),
            number,
            merged,
            result,
        })
    })
}

/// Notes on the saved agent session why it was closed, for the Resume menu.
fn keep_note(app: &mut App, index: usize, number: u64, merged: bool) {
    let Some(id) = app.panes[index].agent_session.clone() else {
        return;
    };
    let note = if merged {
        format!("Merged as PR #{number}")
    } else {
        format!("Closed with PR #{number}")
    };
    super::prefs::change_settings(app, |settings| {
        if settings.tidy_notes.len() >= TIDY_NOTES_MAX {
            settings.tidy_notes.pop_first();
        }
        settings.tidy_notes.insert(id, note);
    });
}

pub(super) fn removed(
    app: &mut App,
    name: &str,
    number: u64,
    merged: bool,
    result: Result<(), String>,
) {
    app.status = match result {
        Ok(()) => format!("Closed {name} after PR #{number} was {}.", verb(merged)),
        Err(error) => format!("Closed {name}, but its worktree stays: {error}"),
    };
}
