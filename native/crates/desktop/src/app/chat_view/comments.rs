//! Review comments on the lines of a reply's diff. They are the same drafts the Review tab keeps.

use super::Msg;
use crate::app::App;
use crate::review_drafts::{self, DraftStatus, ReviewDraft};
use iced::Task;
use std::collections::BTreeSet;

/// The line a comment is started on.
#[derive(Debug, Clone)]
pub struct Place {
    pub folder: String,
    pub path: String,
    pub line: usize,
    pub text: String,
    pub snippet: Vec<String>,
}

#[derive(Debug, Clone)]
pub enum CommentMsg {
    Add(Place),
    Edit(String),
    Text(String),
    Save,
    Cancel,
    Delete(String),
    DeleteAnswer(bool),
    /// Types the folder's open comments into the chat's agent, unsent.
    Send(String),
}

pub(super) fn update(app: &mut App, message: CommentMsg) -> Task<Msg> {
    match message {
        CommentMsg::Add(place) => add(app, place),
        CommentMsg::Edit(id) => {
            keep_open(app);
            app.chat.view.comment = app
                .settings
                .review_drafts
                .iter()
                .find(|draft| draft.id == id && draft.status == DraftStatus::Open)
                .cloned();
        }
        CommentMsg::Text(text) => {
            if let Some(draft) = &mut app.chat.view.comment {
                draft.text = text.chars().take(4000).collect();
            }
        }
        CommentMsg::Save => save(app),
        CommentMsg::Cancel => app.chat.view.comment = None,
        CommentMsg::Delete(id) => ask_delete(app, id),
        CommentMsg::DeleteAnswer(yes) => {
            if let Some((id, _)) = app.chat.view.delete_comment.take().filter(|_| yes) {
                app.chat.view.comment = None;
                store(app, |drafts| drafts.retain(|draft| draft.id != id));
            }
        }
        CommentMsg::Send(folder) => send(app, &folder),
    }
    Task::none()
}

fn store(app: &mut App, change: impl FnOnce(&mut Vec<ReviewDraft>)) {
    crate::app::prefs::change_settings(app, |settings| {
        change(&mut settings.review_drafts);
        review_drafts::keep(&mut settings.review_drafts);
    });
}

/// Keeps what was typed before another comment box opens.
fn keep_open(app: &mut App) {
    let typed = app.chat.view.comment.as_ref();
    if typed.is_some_and(|draft| !draft.text.trim().is_empty()) {
        save(app);
    } else {
        app.chat.view.comment = None;
    }
}

fn add(app: &mut App, place: Place) {
    keep_open(app);
    let created_at = crate::services::now_millis().max(0) as u64;
    app.chat.view.comment = Some(ReviewDraft {
        id: format!("native-{created_at}-{}", place.line),
        folder: place.folder,
        pane_id: None,
        line: place.line,
        end_line: None,
        hash: review_drafts::line_hash(&place.text),
        snippet: place.snippet,
        text: String::new(),
        typed: None,
        status: DraftStatus::Open,
        created_at,
        sent_at: None,
        path: place.path,
    });
}

fn save(app: &mut App) {
    let Some(mut draft) = app.chat.view.comment.take() else {
        return;
    };
    draft.text = draft.text.trim().to_string();
    if draft.text.is_empty() {
        // Saving nothing over a saved comment would delete it, so it is asked first.
        ask_delete(app, draft.id);
        return;
    }
    store(app, |drafts| {
        match drafts.iter_mut().find(|old| old.id == draft.id) {
            Some(old) => *old = draft,
            None => drafts.push(draft),
        }
    });
}

fn ask_delete(app: &mut App, id: String) {
    app.chat.view.delete_comment = app
        .settings
        .review_drafts
        .iter()
        .find(|draft| draft.id == id)
        .map(|draft| (id, draft.place()));
}

fn send(app: &mut App, folder: &str) {
    let Some(session) = app.chat.active_session() else {
        return;
    };
    let Some(index) = app
        .panes
        .iter()
        .position(|pane| pane.snapshot.session == session)
    else {
        app.status = "That session is not open any more.".into();
        return;
    };
    let ready = review_drafts::sendable(&app.settings.review_drafts, folder);
    let body = review_drafts::message(&ready, "", "");
    if body.is_empty() {
        return;
    }
    let ids: BTreeSet<String> = ready.iter().map(|draft| draft.id.clone()).collect();
    match crate::app::pr_watch::insert_into_pane(app, index, &body) {
        Ok(name) => {
            let at = crate::services::now_millis().max(0) as u64;
            store(app, |drafts| {
                for draft in drafts.iter_mut().filter(|draft| ids.contains(&draft.id)) {
                    draft.status = DraftStatus::Sent;
                    draft.sent_at = Some(at);
                }
            });
            app.status = format!("Added the comments to {name}. Press Enter there to send.");
        }
        Err(error) => app.status = error,
    }
}
