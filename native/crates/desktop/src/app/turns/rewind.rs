//! Rewind, edit, try another way and undo on the chat: each restore is previewed, confirmed and keeps what it replaces.

use super::try_again::{self, TryMade};
use super::*;
use crate::app::sidebar;
use crate::rewind_plan::{
    file_list_text, files_word, rewind_plan, short_text, time_label, PlanFile, RewindPlan,
};
use crate::turns_state::{Edit, RestoreAsk, Then};
use dawsha_chat::Turn;
use dawsha_turns::checkpoint_store::{list_checkpoints, restore_checkpoint, RestoreOutcome};
use dawsha_turns::rewind::{rewind_info, RewindFileInfo};
use iced::widget::text_editor;
use std::collections::BTreeMap;

const STOP_FIRST: &str = "Stop the agent first";
const NOTHING: &str =
    "This message and the replies after it changed no files, so there is nothing to put back.";
const ALL_CHANGED: &str = "Every file was changed after that, so none can be put back.";

/// A file in a rewind's list.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Row {
    pub file: PlanFile,
    pub is_new: bool,
}

/// What a rewind to a message would do.
#[derive(Debug, Clone)]
pub struct Preview {
    pub session: SessionId,
    pub message: String,
    pub plan: RewindPlan,
    pub put: Vec<Row>,
    pub kept: Vec<Row>,
}

#[derive(Debug, Clone)]
pub enum RewindMsg {
    Listed(SessionId, BTreeMap<String, String>),
    Copy(String),
    Ask(String),
    Asked(Result<Preview, String>),
    Confirm,
    Cancel,
    Restored(Box<RestoreAsk>, Result<RestoreOutcome, String>),
    Redo,
    Undo(CardKey),
    UndoRedo,
    DismissUndo,
    Edit(String),
    EditReady(Result<Preview, String>),
    EditText(text_editor::Action),
    EditSend,
    /// The files as they are at the moment of sending.
    EditChecked(Result<Preview, String>, String),
    EditCancel,
    Try(String),
    TryAgent(Kind),
    TryText(text_editor::Action),
    TryBring(bool),
    TryStart,
    TryMade(Result<TryMade, String>),
    TryCancel,
}

pub(super) fn wrap(message: RewindMsg) -> Msg {
    super::msg(TurnMsg::Rewind(message))
}

fn working(app: &App, session: SessionId) -> bool {
    app.panes.iter().any(|pane| {
        pane.snapshot.session == session
            && !pane.ended()
            && pane.activity == Some(dawsha_status::rules::RuleState::Working)
    })
}

pub(super) fn thread(app: &App) -> impl Iterator<Item = &Turn> {
    app.chat.stretches.iter().flat_map(|stretch| &stretch.turns)
}

/// Looks up which of the active agent's messages have a snapshot, when its messages changed.
pub(super) fn list(app: &mut App) -> Task<Msg> {
    let Some(stretch) = app.chat.stretches.last() else {
        return Task::none();
    };
    let session = stretch.session;
    let ids: Vec<String> = stretch
        .turns
        .iter()
        .filter(|turn| turn.role == "user" && !turn.id.is_empty())
        .map(|turn| turn.id.clone())
        .collect();
    let listed = Some((session, ids.clone()));
    if app.turns.rewind.listed == listed {
        return Task::none();
    }
    let (Some(folder), Some(id)) = (folder_of(app, session), agent_id(app, session)) else {
        return Task::none();
    };
    app.turns.rewind.listed = listed;
    crate::work::perform(
        async move { list_checkpoints(&folder, &id, &ids) },
        move |found| wrap(RewindMsg::Listed(session, found)),
    )
}

fn preview(
    session: SessionId,
    folder: &str,
    agent: &str,
    reference: &str,
    message: String,
    plan: RewindPlan,
) -> Result<Preview, String> {
    let wanted: Vec<(String, Option<i64>)> = plan
        .files
        .iter()
        .map(|file| (file.path.clone(), file.touched_at))
        .collect();
    let infos: Vec<RewindFileInfo> = if wanted.is_empty() {
        Vec::new()
    } else {
        rewind_info(folder, agent, reference, &wanted)?
    };
    let (mut put, mut kept) = (Vec::new(), Vec::new());
    for file in &plan.files {
        if let Some(info) = infos.iter().find(|info| info.path == file.path) {
            let list = if info.changed_since {
                &mut kept
            } else {
                &mut put
            };
            list.push(Row {
                file: file.clone(),
                is_new: info.is_new,
            });
        }
    }
    Ok(Preview {
        session,
        message,
        plan,
        put,
        kept,
    })
}

/// Reads the preview of `message` off the window's thread, unless the agent is working.
fn look_up(
    app: &mut App,
    message: String,
    then: fn(Result<Preview, String>) -> RewindMsg,
) -> Task<Msg> {
    let Some(session) = app.chat.active_session() else {
        return Task::none();
    };
    if working(app, session) {
        app.status = STOP_FIRST.into();
        return Task::none();
    }
    let (Some(folder), Some(agent), Some(reference), Some(plan)) = (
        folder_of(app, session),
        agent_id(app, session),
        app.turns.rewind.refs.get(&message).cloned(),
        rewind_plan(thread(app), &message),
    ) else {
        return Task::none();
    };
    crate::work::perform(
        async move { preview(session, &folder, &agent, &reference, message, plan) },
        move |result| wrap(then(result)),
    )
}

fn restore_of(app: &App, session: SessionId, message: &str, then: Then) -> Option<RestoreAsk> {
    Some(RestoreAsk {
        session,
        folder: folder_of(app, session)?,
        agent: agent_id(app, session)?,
        reference: app.turns.rewind.refs.get(message)?.clone(),
        paths: Vec::new(),
        title: String::new(),
        body: String::new(),
        button: String::new(),
        put: Vec::new(),
        kept: Vec::new(),
        then,
    })
}

fn asked(app: &mut App, result: Result<Preview, String>) {
    let preview = match result {
        Ok(preview) => preview,
        Err(error) => {
            app.status = error;
            return;
        }
    };
    if preview.put.is_empty() {
        app.status = if preview.kept.is_empty() {
            NOTHING
        } else {
            ALL_CHANGED
        }
        .into();
        return;
    }
    let count = preview.put.len();
    let then = Then::Rewind {
        message: preview.message.clone(),
        at: preview.plan.at,
        kept: preview.kept.len(),
    };
    let Some(mut ask) = restore_of(app, preview.session, &preview.message, then) else {
        return;
    };
    let when = time_label(preview.plan.at).map_or("before that message".to_string(), |time| {
        format!("at {time}")
    });
    ask.title = format!("Rewind to before “{}”?", short_text(&preview.plan.text));
    ask.body = format!(
        "{} back to how {} {when}. Files you changed yourself after that are left alone.",
        if count == 1 {
            "This file goes".to_string()
        } else {
            format!("These {count} files go")
        },
        if count == 1 { "it was" } else { "they were" },
    );
    ask.button = format!("Put back {}", files_word(count));
    ask.paths = preview
        .put
        .iter()
        .map(|row| row.file.path.clone())
        .collect();
    ask.put = preview.put;
    ask.kept = preview.kept;
    app.turns.rewind.ask = Some(ask);
}

/// Restores off the window's thread. A restore of a checkpoint saves the current files first.
fn restore(app: &mut App, ask: RestoreAsk) -> Task<Msg> {
    if working(app, ask.session) {
        app.status = STOP_FIRST.into();
        return Task::none();
    }
    if app.turns.rewind.busy {
        return Task::none();
    }
    app.turns.rewind.busy = true;
    let held = ask.clone();
    crate::work::perform(
        async move { restore_checkpoint(&ask.folder, &ask.agent, &ask.reference, &ask.paths) },
        move |result| wrap(RewindMsg::Restored(Box::new(held.clone()), result)),
    )
}

fn restored(app: &mut App, done: RestoreAsk, result: Result<RestoreOutcome, String>) -> Task<Msg> {
    app.turns.rewind.busy = false;
    let outcome = match result {
        Ok(outcome) => outcome,
        Err(error) => {
            app.status = error;
            return Task::none();
        }
    };
    let skipped = outcome.skipped.len();
    match done.then {
        Then::Rewind { message, at, kept } => {
            if kept + skipped > 0 {
                let count = kept + skipped;
                app.status = format!(
                    "{} changed after the snapshot and {}.",
                    files_word(count),
                    if count == 1 {
                        "was left as it is"
                    } else {
                        "were left as they are"
                    }
                );
            }
            let mark = crate::turns_state::Mark {
                session: done.session,
                message,
                at,
                paths: done.paths,
                before_undo: outcome.before_undo,
            };
            keep_mark(app, Some(&mark));
            app.turns.rewind.mark = Some(mark);
        }
        Then::Redo => {
            keep_mark(app, None);
            app.turns.rewind.mark = None;
        }
        Then::Undo => {
            let skip = if skipped == 0 {
                String::new()
            } else {
                let were = if skipped == 1 { " was" } else { "s were" };
                format!(" {skipped} ignored file{were} left as they are.")
            };
            let redo = outcome.before_undo.map(|reference| RestoreAsk {
                reference,
                then: Then::UndoRedo,
                ..done
            });
            app.turns.rewind.undone = Some((format!("Reply undone.{skip}"), redo));
        }
        Then::UndoRedo => {}
        Then::Send(text) => {
            keep_mark(app, None);
            app.turns.rewind.mark = None;
            app.turns.rewind.edit = None;
            return resend(app, done.session, text);
        }
    }
    Task::none()
}

/// Saves the offered Redo, so closing the window does not lose it.
fn keep_mark(app: &mut App, mark: Option<&crate::turns_state::Mark>) {
    let saved = mark.and_then(|mark| {
        Some(crate::settings::SavedMark {
            agent_session: agent_id(app, mark.session)?,
            message: mark.message.clone(),
            at: mark.at,
            paths: mark.paths.clone(),
            before_undo: mark.before_undo.clone(),
        })
    });
    super::super::change_settings(app, |s| s.rewind_mark = saved);
}

/// Offers the saved Redo again once its agent session is on screen.
pub(in crate::app) fn restore_mark(app: &mut App) {
    let open = |session: SessionId| app.panes.iter().any(|p| p.snapshot.session == session);
    if app
        .turns
        .rewind
        .mark
        .as_ref()
        .is_some_and(|m| open(m.session))
    {
        return;
    }
    let Some(saved) = app.settings.rewind_mark.as_ref() else {
        return;
    };
    let found = app
        .panes
        .iter()
        .find(|pane| pane.agent_session.as_ref() == Some(&saved.agent_session));
    if let Some(pane) = found {
        app.turns.rewind.mark = Some(crate::turns_state::Mark {
            session: pane.snapshot.session,
            message: saved.message.clone(),
            at: saved.at,
            paths: saved.paths.clone(),
            before_undo: saved.before_undo.clone(),
        });
    }
}

/// Sends the edited text the way the composer does, leaving what is typed there.
fn resend(app: &mut App, session: SessionId, text: String) -> Task<Msg> {
    let ended = app
        .panes
        .iter()
        .any(|pane| pane.snapshot.session == session && pane.ended());
    if app.chat.active_session() != Some(session) || ended {
        app.chat.set_draft(&text);
        app.status = "The files were put back. The new text is in the composer.".into();
        return Task::none();
    }
    let draft = std::mem::replace(&mut app.chat.draft, text);
    let attachments = std::mem::take(&mut app.chat.attachments);
    let task = super::super::chat::send(app);
    app.chat.set_draft(&draft);
    app.chat.attachments = attachments;
    task
}

fn redo(app: &mut App) {
    let Some(mark) = app.turns.rewind.mark.clone() else {
        return;
    };
    let Some(reference) = mark.before_undo else {
        return;
    };
    if working(app, mark.session) {
        app.status = STOP_FIRST.into();
        return;
    }
    let (Some(folder), Some(agent)) = (folder_of(app, mark.session), agent_id(app, mark.session))
    else {
        return;
    };
    app.turns.rewind.ask = Some(RestoreAsk {
        session: mark.session,
        folder,
        agent,
        reference,
        title: "Undo the rewind?".into(),
        body: format!(
            "This puts {} back to what the replies had made of {}.",
            file_list_text(&mark.paths),
            if mark.paths.len() == 1 { "it" } else { "them" }
        ),
        button: format!("Put back {}", files_word(mark.paths.len())),
        paths: mark.paths,
        put: Vec::new(),
        kept: Vec::new(),
        then: Then::Redo,
    });
}

pub(super) fn project_of_session(
    app: &App,
    session: SessionId,
) -> Option<crate::frame::project::Project> {
    let id = sidebar::sessions(app)
        .into_iter()
        .find(|found| found.id == session.0)?
        .project;
    sidebar::projects(app).into_iter().find(|p| p.id == id)
}

fn agent_name(app: &App, session: SessionId) -> &'static str {
    app.panes
        .iter()
        .find(|pane| pane.snapshot.session == session)
        .map_or("The agent", |pane| pane.kind.label())
}

fn undo(app: &mut App, key: CardKey) {
    let (session, message) = (key.0, key.1.clone());
    if working(app, session) {
        app.status = format!(
            "{} is still working. Wait for the reply to finish.",
            agent_name(app, session)
        );
        return;
    }
    let Some(paths) = app
        .turns
        .summary(&key)
        .map(|s| s.files.iter().map(|f| f.path.clone()).collect::<Vec<_>>())
    else {
        return;
    };
    let Some(mut ask) = restore_of(app, session, &message, Then::Undo) else {
        return;
    };
    ask.title = "Undo this reply".into();
    ask.body = format!(
        "Undo {}'s changes to {}? Other files stay as they are.",
        agent_name(app, session),
        file_list_text(&paths)
    );
    ask.button = format!("Undo changes to {}", files_word(paths.len()));
    ask.paths = paths;
    app.turns.rewind.ask = Some(ask);
}

fn redo_undo(app: &mut App) {
    let Some((_, Some(mut ask))) = app.turns.rewind.undone.take() else {
        return;
    };
    ask.title = "Redo".into();
    ask.body = format!(
        "Restore {}'s changes to {}?",
        agent_name(app, ask.session),
        file_list_text(&ask.paths)
    );
    ask.button = format!("Redo changes to {}", files_word(ask.paths.len()));
    app.turns.rewind.ask = Some(ask);
}

fn edit_ready(app: &mut App, result: Result<Preview, String>) {
    match result {
        Ok(preview) => {
            app.turns.rewind.edit = Some(Edit {
                session: preview.session,
                message: preview.message,
                content: text_editor::Content::with_text(&preview.plan.text),
                paths: preview.put.into_iter().map(|row| row.file.path).collect(),
            });
        }
        Err(error) => app.status = error,
    }
}

fn edit_send(app: &mut App) -> Task<Msg> {
    let Some(edit) = app.turns.rewind.edit.as_ref() else {
        return Task::none();
    };
    let text = edit.content.text().trim().to_string();
    if text.is_empty() {
        return Task::none();
    }
    let (session, message) = (edit.session, edit.message.clone());
    if working(app, session) {
        app.status = STOP_FIRST.into();
        return Task::none();
    }
    if app.chat.active_session() != Some(session) || app.turns.rewind.busy {
        return Task::none();
    }
    // Looked up again: a file changed since the box opened must be left alone.
    let (Some(folder), Some(agent), Some(reference), Some(plan)) = (
        folder_of(app, session),
        agent_id(app, session),
        app.turns.rewind.refs.get(&message).cloned(),
        rewind_plan(thread(app), &message),
    ) else {
        return Task::none();
    };
    crate::work::perform(
        async move { preview(session, &folder, &agent, &reference, message, plan) },
        move |result| wrap(RewindMsg::EditChecked(result, text.clone())),
    )
}

fn edit_checked(app: &mut App, result: Result<Preview, String>, text: String) -> Task<Msg> {
    let preview = match result {
        Ok(preview) => preview,
        Err(error) => {
            app.status = error;
            return Task::none();
        }
    };
    let open = app.turns.rewind.edit.as_ref();
    if open.is_none_or(|edit| edit.message != preview.message) {
        return Task::none();
    }
    if preview.put.is_empty() {
        app.turns.rewind.edit = None;
        return resend(app, preview.session, text);
    }
    let then = Then::Send(text);
    let Some(mut ask) = restore_of(app, preview.session, &preview.message, then) else {
        return Task::none();
    };
    ask.paths = preview.put.into_iter().map(|row| row.file.path).collect();
    restore(app, ask)
}

pub(super) fn update(app: &mut App, message: RewindMsg) -> Task<Msg> {
    match message {
        RewindMsg::Listed(session, refs) => {
            if app.chat.active_session() == Some(session) {
                app.turns.rewind.refs = refs;
            }
        }
        RewindMsg::Copy(text) => return super::super::clips::copied(app, text),
        RewindMsg::Ask(id) => return look_up(app, id, RewindMsg::Asked),
        RewindMsg::Asked(result) => asked(app, result),
        RewindMsg::Confirm => {
            if let Some(ask) = app.turns.rewind.ask.take() {
                return restore(app, ask);
            }
        }
        RewindMsg::Cancel => app.turns.rewind.ask = None,
        RewindMsg::Restored(done, result) => return restored(app, *done, result),
        RewindMsg::Redo => redo(app),
        RewindMsg::Undo(key) => undo(app, key),
        RewindMsg::UndoRedo => redo_undo(app),
        RewindMsg::DismissUndo => app.turns.rewind.undone = None,
        RewindMsg::Edit(id) => return look_up(app, id, RewindMsg::EditReady),
        RewindMsg::EditReady(result) => edit_ready(app, result),
        RewindMsg::EditText(action) => {
            if let Some(edit) = app.turns.rewind.edit.as_mut() {
                edit.content.perform(action);
            }
        }
        RewindMsg::EditSend => return edit_send(app),
        RewindMsg::EditChecked(result, text) => return edit_checked(app, result, text),
        RewindMsg::EditCancel => app.turns.rewind.edit = None,
        RewindMsg::Try(id) => try_again::open(app, id),
        RewindMsg::TryAgent(kind) => {
            if let Some(dialog) = app.turns.rewind.try_again.as_mut() {
                dialog.agent = kind;
            }
        }
        RewindMsg::TryText(action) => {
            if let Some(dialog) = app.turns.rewind.try_again.as_mut() {
                if action.is_edit() {
                    dialog.error = None;
                }
                dialog.content.perform(action);
            }
        }
        RewindMsg::TryBring(on) => {
            if let Some(dialog) = app.turns.rewind.try_again.as_mut() {
                dialog.bring = on;
            }
        }
        RewindMsg::TryStart => return try_again::start(app),
        RewindMsg::TryMade(result) => try_again::made(app, result),
        RewindMsg::TryCancel => {
            if app
                .turns
                .rewind
                .try_again
                .as_ref()
                .is_some_and(|dialog| !dialog.busy)
            {
                app.turns.rewind.try_again = None;
            }
        }
    }
    Task::none()
}
