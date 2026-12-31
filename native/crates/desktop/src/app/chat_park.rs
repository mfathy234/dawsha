//! Puts the message being written aside, and brings a parked one back.
//!
//! The list is kept in memory and read from disk once for each conversation, so drawing it costs nothing.

use super::{App, Msg};
use crate::parked::ParkedMessage;
use crate::quotes::{QuoteDraft, QuoteList};
use dawsha_core::ids::SessionId;
use iced::Task;
use std::path::{Path, PathBuf};

/// The parked messages of one session.
#[derive(Clone, Debug, Default)]
pub struct Shelf {
    /// The conversation they are saved under; None while the agent has not named it.
    conversation: Option<String>,
    items: Vec<ParkedMessage>,
}

fn folder() -> PathBuf {
    dawsha_supervisor::paths::data_dir().join("parked-messages")
}

fn now() -> u64 {
    crate::services::now_millis().max(0).unsigned_abs()
}

/// The parked messages of a session, newest first.
pub(crate) fn list(app: &App, session: SessionId) -> &[ParkedMessage] {
    app.chat
        .parked
        .get(&session)
        .map_or(&[], |shelf| shelf.items.as_slice())
}

/// The first words of a parked message, or what else it holds.
pub(crate) fn title(item: &ParkedMessage) -> &str {
    let words = item.text.lines().map(str::trim).find(|l| !l.is_empty());
    let quote = || item.quotes.first().map(|quote| quote.quote.trim());
    words.or_else(quote).unwrap_or("Files only")
}

/// Saves what waited for the conversation's name under it, and reads what was parked there before.
fn name_shelf(shelf: &mut Shelf, folder: &Path, conversation: &str) -> Result<(), String> {
    if shelf.conversation.is_none() {
        while let Some(item) = shelf.items.last() {
            crate::parked::park_with_quotes(
                folder,
                conversation,
                &item.text,
                &item.attachments,
                &item.quotes,
                item.parked_at,
            )?;
            shelf.items.pop();
        }
    }
    shelf.items = crate::parked::list(folder, conversation)?;
    shelf.conversation = Some(conversation.to_string());
    Ok(())
}

/// Ties the parked messages of a session to its conversation, once the agent has named it.
pub(super) fn follow(app: &mut App, session: SessionId, conversation: &str) {
    let shelf = app.chat.parked.entry(session).or_default();
    if shelf.conversation.as_deref() == Some(conversation) {
        return;
    }
    if let Err(error) = name_shelf(shelf, &folder(), conversation) {
        app.chat.error = Some(error);
    }
}

fn quotes(app: &App, session: SessionId) -> &[QuoteDraft] {
    app.chat
        .quotes
        .get(&session)
        .map_or(&[], |quotes| quotes.items.as_slice())
}

fn writing(app: &App, session: SessionId) -> bool {
    !app.chat.draft.trim().is_empty()
        || !app.chat.attachments.is_empty()
        || !quotes(app, session).is_empty()
}

/// Puts what is in the message box aside and empties the box. Nothing is lost when it cannot be saved.
fn put_aside(app: &mut App, session: SessionId) -> Result<(), String> {
    let quoted = quotes(app, session).to_vec();
    let files: Vec<PathBuf> = app
        .chat
        .attachments
        .iter()
        .map(|file| PathBuf::from(&file.path))
        .collect();
    let text = app.chat.draft.clone();
    let shelf = app.chat.parked.entry(session).or_default();
    let item = match &shelf.conversation {
        Some(conversation) => {
            crate::parked::park_with_quotes(&folder(), conversation, &text, &files, &quoted, now())?
        }
        None => ParkedMessage {
            id: format!("waiting-{}-{}", shelf.items.len(), now()),
            text,
            attachments: files,
            quotes: quoted,
            missing_attachments: Vec::new(),
            parked_at: now(),
        },
    };
    shelf.items.insert(0, item);
    app.chat.set_draft("");
    app.chat.attachments.clear();
    app.chat.quotes.remove(&session);
    Ok(())
}

/// Takes a message out of the list, from the disk too.
fn take(app: &mut App, session: SessionId, id: &str) -> Result<Option<ParkedMessage>, String> {
    let Some(shelf) = app.chat.parked.get_mut(&session) else {
        return Ok(None);
    };
    let Some(at) = shelf.items.iter().position(|item| item.id == id) else {
        return Ok(None);
    };
    if let Some(conversation) = &shelf.conversation {
        // Read again, for files that came back or went since.
        shelf.items[at] = crate::parked::bring_one(&folder(), conversation, id)?;
        crate::parked::remove(&folder(), conversation, id)?;
    }
    Ok(Some(shelf.items.remove(at)))
}

fn fill(app: &mut App, session: SessionId, item: ParkedMessage) {
    app.chat.set_draft(&item.text);
    app.chat.attachments = item
        .attachments
        .iter()
        .map(|path| crate::chat::ChatAttachment {
            path: path.to_string_lossy().into_owned(),
            image: None,
        })
        .collect();
    if !item.quotes.is_empty() {
        let mut list = QuoteList::new(session);
        list.items = item.quotes;
        app.chat.quotes.insert(session, list);
    }
    let gone = item.missing_attachments;
    app.chat.error = match gone.len() {
        0 => None,
        1 => Some(format!("{} is no longer there.", gone[0])),
        _ => Some(format!("{} are no longer there.", gone.join(", "))),
    };
}

fn bring_back(app: &mut App, session: SessionId, id: &str) -> Result<(), String> {
    let Some(item) = take(app, session, id)? else {
        return Ok(());
    };
    // What is being written goes aside first, so bringing one back never writes over it.
    if writing(app, session) {
        put_aside(app, session)?;
    }
    fill(app, session, item);
    app.chat.parked_open = false;
    Ok(())
}

fn focus_box(app: &mut App, session: SessionId, done: Result<(), String>) -> Task<Msg> {
    if let Err(error) = done {
        app.chat.error = Some(error);
    }
    iced::widget::operation::focus(super::composer_id(session))
}

/// Brings one parked message back into the box.
pub(super) fn bring(app: &mut App, id: &str) -> Task<Msg> {
    let Some(session) = app.chat.active_session() else {
        return Task::none();
    };
    let done = bring_back(app, session, id);
    focus_box(app, session, done)
}

/// Forgets one parked message, after the person said so.
pub(super) fn remove(app: &mut App, id: &str) {
    let Some(session) = app.chat.active_session() else {
        return;
    };
    if let Err(error) = take(app, session, id) {
        app.chat.error = Some(error);
    }
}

/// Ctrl+S: puts the message aside, or with an empty box brings the newest one back.
pub(super) fn toggle(app: &mut App) -> Task<Msg> {
    let Some(session) = app.chat.active_session() else {
        return Task::none();
    };
    let done = if writing(app, session) {
        app.chat.error = None;
        put_aside(app, session)
    } else {
        match list(app, session).first().map(|item| item.id.clone()) {
            Some(id) => bring_back(app, session, &id),
            None => Ok(()),
        }
    };
    focus_box(app, session, done)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn messages_parked_before_the_conversation_has_a_name_are_kept_under_it() {
        let folder = std::env::temp_dir().join(format!("dawsha-shelf-{}", std::process::id()));
        crate::parked::park(&folder, "conversation_1", "older", &[], 1).expect("park");
        let waiting = |text: &str, at| ParkedMessage {
            id: format!("waiting-{at}"),
            text: text.into(),
            attachments: Vec::new(),
            quotes: Vec::new(),
            missing_attachments: Vec::new(),
            parked_at: at,
        };
        let mut shelf = Shelf {
            conversation: None,
            items: vec![waiting("newest", 3), waiting("middle", 2)],
        };
        name_shelf(&mut shelf, &folder, "conversation_1").expect("named");
        let texts: Vec<_> = shelf.items.iter().map(|item| item.text.as_str()).collect();
        assert_eq!(texts, ["newest", "middle", "older"]);
        let saved = crate::parked::list(&folder, "conversation_1").expect("list");
        assert_eq!(saved, shelf.items);
        std::fs::remove_dir_all(folder).expect("remove test folder");
    }
}
