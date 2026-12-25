//! "Try another way": a new session in its own worktree, with the files as they were before a message.

use super::rewind::{project_of_session, thread, wrap, RewindMsg};
use super::*;
use crate::rewind_plan::{next_try_number, short_text, tried_title};
use crate::turns_state::{TriedFrom, TryDialog};
use dawsha_chat::Turn;
use dawsha_core::local_path::is_local;
use dawsha_turns::rewind::apply_checkpoint_to_worktree;
use dawsha_workspace::SessionWorktree;
use iced::widget::text_editor;
use std::path::Path;

#[derive(Debug, Clone)]
pub struct TryMade {
    worktree: SessionWorktree,
    prompt: String,
    note: Option<String>,
}

pub(super) fn open(app: &mut App, message: String) {
    let Some(session) = app.chat.active_session() else {
        return;
    };
    let Some(turn) = thread(app).find(|turn| turn.role == "user" && turn.id == message) else {
        return;
    };
    let (text, at) = (turn.text.clone(), turn.at);
    let Some(pane) = app.panes.iter().find(|p| p.snapshot.session == session) else {
        return;
    };
    app.turns.rewind.try_again = Some(TryDialog {
        session,
        message,
        agent: pane.kind,
        title: pane.name.clone(),
        number: next_try_number(&pane.name),
        at,
        heading: short_text(&text),
        content: text_editor::Content::with_text(&text),
        bring: true,
        busy: false,
        error: None,
    });
}

/// The conversation before `message`, saved as a handoff file for the new session.
fn save_conversation(
    project: &dawsha_recap::handoff_transcript::ProjectRef,
    agent: Kind,
    session_id: &str,
    turns: &[Turn],
    message: &str,
) -> Option<String> {
    use dawsha_recap::handoff_transcript::{write_handoff_transcript, HandoffTranscriptResult};
    use dawsha_recap::transcript::{Entry, TranscriptDoc};
    let at = turns
        .iter()
        .position(|turn| turn.role == "user" && turn.id == message)?;
    let text = turns[at].text.clone();
    let plain = |words: &str| words.split_whitespace().collect::<Vec<_>>().join(" ");
    let later_same = turns[at + 1..]
        .iter()
        .filter(|turn| turn.role == "user" && plain(&turn.text) == plain(&text))
        .count();
    let entries = turns
        .iter()
        .map(|turn| match (turn.role.as_str(), &turn.tool) {
            (_, Some(call)) => Entry::Tool {
                name: call.verb.clone(),
                arg: call.target.clone(),
            },
            ("user", None) => Entry::User(turn.text.clone()),
            _ => Entry::Assistant(turn.text.clone()),
        })
        .collect();
    let value = serde_json::json!({
        "projectId": project.id,
        "agent": agent.agent()?,
        "sessionId": session_id,
        "cut": { "text": text, "laterSame": later_same },
    });
    let doc = TranscriptDoc {
        title: short_text(&text),
        agent: agent.label().to_string(),
        model: None,
        project: project.name.clone(),
        folder: project.folder.clone(),
        session_id: Some(session_id.to_string()),
        started_at: turns.first().and_then(|turn| turn.at),
        ended_at: turns.last().and_then(|turn| turn.at),
        entries,
        scrollback: None,
        changes: None,
    };
    let dir = dawsha_supervisor::paths::data_dir().join("handoffs");
    let saved = write_handoff_transcript(
        std::slice::from_ref(project),
        &dir,
        &value,
        chrono::Local::now(),
        |_, _, _| Ok(Some(doc)),
    );
    match saved {
        HandoffTranscriptResult::Saved { path } => Some(path.display().to_string()),
        _ => None,
    }
}

pub(super) fn start(app: &mut App) -> Task<Msg> {
    let Some(dialog) = app.turns.rewind.try_again.as_ref() else {
        return Task::none();
    };
    if dialog.busy {
        return Task::none();
    }
    let typed = dialog.content.text().trim().to_string();
    let (session, message, bring) = (dialog.session, dialog.message.clone(), dialog.bring);
    let from = app
        .panes
        .iter()
        .find(|p| p.snapshot.session == session)
        .map(|p| p.kind);
    let project = project_of_session(app, session);
    let found = (
        project,
        from,
        agent_id(app, session),
        app.turns.rewind.refs.get(&message).cloned(),
    );
    let Some(dialog) = app.turns.rewind.try_again.as_mut() else {
        return Task::none();
    };
    if typed.is_empty() {
        dialog.error = Some("The message cannot be empty.".into());
        return Task::none();
    }
    let (Some(project), Some(from), Some(agent), Some(reference)) = found else {
        dialog.error = Some("Could not start the new session.".into());
        return Task::none();
    };
    if !is_local(Path::new(&project.folder)) {
        dialog.error = Some("Network and device paths are not used.".into());
        return Task::none();
    }
    dialog.busy = true;
    dialog.error = None;
    let turns: Vec<Turn> = thread(app).cloned().collect();
    let project = dawsha_recap::handoff_transcript::ProjectRef {
        id: project.id,
        name: project.name,
        folder: project.folder,
    };
    crate::work::perform(
        async move {
            let short = crate::worktree_launch::short_id(std::time::SystemTime::now());
            let worktree = crate::worktree_launch::create_worktree(&project.folder, &short, None)?;
            apply_checkpoint_to_worktree(&project.folder, &agent, &reference, &worktree.path)
                .map_err(|error| {
                    format!(
                        "The worktree {} was made, but the files could not be copied into it. {error}",
                        worktree.path
                    )
                })?;
            let saved = bring
                .then(|| save_conversation(&project, from, &agent, &turns, &message))
                .flatten();
            let note = (bring && saved.is_none()).then(|| {
                "The conversation could not be saved, so the new session starts without it."
                    .to_string()
            });
            let prompt = match saved {
                Some(path) => format!(
                    "This is a new attempt. The earlier conversation of a {} session in {} is saved at \"{path}\". Read it first for context. The files are as they were just before the message below, so later work from that session is not here.\n\n{typed}",
                    from.label(),
                    project.name
                ),
                None => typed,
            };
            Ok(TryMade {
                worktree,
                prompt,
                note,
            })
        },
        |made| wrap(RewindMsg::TryMade(made)),
    )
}

pub(super) fn made(app: &mut App, result: Result<TryMade, String>) {
    let made = match result {
        Ok(made) => made,
        Err(error) => {
            if let Some(dialog) = app.turns.rewind.try_again.as_mut() {
                dialog.busy = false;
                dialog.error = Some(error);
            } else {
                app.status = error;
            }
            return;
        }
    };
    let Some(dialog) = app.turns.rewind.try_again.take() else {
        app.status = format!("The worktree {} was made.", made.worktree.path);
        return;
    };
    let Some(project) = project_of_session(app, dialog.session) else {
        return;
    };
    let Some(index) = crate::app::LAUNCHERS
        .iter()
        .position(|(kind, _, _)| *kind == dialog.agent)
    else {
        return;
    };
    if let Some(note) = made.note {
        app.status = note;
    }
    app.turns.rewind.naming.push(TriedFrom {
        cwd: made.worktree.path.clone(),
        name: tried_title(&dialog.title),
        title: dialog.title,
        at: dialog.at,
        number: dialog.number,
        session: None,
    });
    super::super::worktree_flow::launch_in_worktree(
        app,
        index,
        &project.folder,
        made.worktree.path,
        Some(made.prompt),
    );
    app.layout = crate::app::sessions::shown_layout(app);
}

/// Names each tried session once its agent's pane is there.
pub(in crate::app) fn tick(app: &mut App) {
    let mut named = Vec::new();
    for tried in &mut app.turns.rewind.naming {
        if tried.session.is_some() {
            continue;
        }
        let found = app.panes.iter().find(|pane| {
            pane.kind.agent().is_some()
                && super::super::worktree_flow::pane_in_folder(pane, &tried.cwd)
        });
        if let Some(pane) = found {
            tried.session = Some(pane.snapshot.session);
            named.push((pane.snapshot.session.0, tried.name.clone()));
        }
    }
    for (session, name) in named {
        super::super::care::change(app, session, |mine| mine.name = Some(name));
    }
}
