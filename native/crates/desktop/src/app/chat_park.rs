//! Parks the chat draft and restores the newest parked one.

use super::{App, Msg};
use dawsha_core::ids::SessionId;
use iced::Task;
use std::path::{Path, PathBuf};

fn folder() -> PathBuf {
    dawsha_supervisor::paths::data_dir().join("parked-messages")
}

fn key(app: &App, session: SessionId) -> Option<String> {
    let pane = app
        .panes
        .iter()
        .find(|pane| pane.snapshot.session == session)?;
    Some(pane.agent_session.clone()?)
}

fn paths(attachments: &[crate::chat::ChatAttachment]) -> Vec<PathBuf> {
    attachments
        .iter()
        .map(|attachment| PathBuf::from(&attachment.path))
        .collect()
}

fn save(
    folder: &Path,
    conversation: &str,
    text: &str,
    attachments: &[crate::chat::ChatAttachment],
    quotes: &[crate::quotes::QuoteDraft],
) -> Result<(), String> {
    crate::parked::park_with_quotes(
        folder,
        conversation,
        text,
        &paths(attachments),
        quotes,
        crate::services::now_millis().max(0) as u64,
    )
    .map(|_| ())
}

pub(crate) fn list(
    app: &App,
    session: SessionId,
) -> Result<Vec<crate::parked::ParkedMessage>, String> {
    let Some(conversation) = key(app, session) else {
        return Ok(app
            .chat
            .parked_waiting
            .get(&session)
            .cloned()
            .unwrap_or_default());
    };
    crate::parked::list(&folder(), &conversation)
}

pub(super) fn remove(app: &mut App, id: &str) {
    let Some(session) = app.chat.active_session() else {
        return;
    };
    let Some(conversation) = key(app, session) else {
        if let Some(items) = app.chat.parked_waiting.get_mut(&session) {
            items.retain(|item| item.id != id);
        }
        return;
    };
    if let Err(error) = crate::parked::remove(&folder(), &conversation, id) {
        app.chat.error = Some(error);
    }
}

fn restore(app: &mut App, session: SessionId, item: crate::parked::ParkedMessage) {
    app.chat.set_draft(&item.text);
    app.chat.attachments = item
        .attachments
        .iter()
        .map(|path| crate::chat::ChatAttachment {
            path: path.to_string_lossy().into_owned(),
            image: None,
        })
        .collect();
    let quotes = app
        .chat
        .quotes
        .entry(session)
        .or_insert_with(|| crate::quotes::QuoteList::new(session));
    quotes.items = item.quotes;
    app.chat.error = (!item.missing_attachments.is_empty()).then(|| {
        format!(
            "{} is no longer there.",
            item.missing_attachments.join(", ")
        )
    });
}

pub(super) fn bring(app: &mut App, id: &str) -> Task<Msg> {
    let Some(session) = app.chat.active_session() else {
        return Task::none();
    };
    let Some(conversation) = key(app, session) else {
        let Some(items) = app.chat.parked_waiting.get_mut(&session) else {
            return Task::none();
        };
        let Some(at) = items.iter().position(|item| item.id == id) else {
            return Task::none();
        };
        let quotes = app
            .chat
            .quotes
            .get(&session)
            .map_or(&[][..], |quotes| quotes.items.as_slice());
        let current = !app.chat.draft.trim().is_empty()
            || !app.chat.attachments.is_empty()
            || !quotes.is_empty();
        let parked_current = current.then(|| crate::parked::ParkedMessage {
            id: format!("waiting-{}", crate::services::now_millis()),
            text: app.chat.draft.clone(),
            attachments: paths(&app.chat.attachments),
            quotes: quotes.to_vec(),
            missing_attachments: Vec::new(),
            parked_at: crate::services::now_millis().max(0) as u64,
        });
        let item = items.remove(at);
        if let Some(parked) = parked_current {
            items.insert(0, parked);
        }
        restore(app, session, item);
        app.chat.parked_open = false;
        return Task::none();
    };
    let folder = folder();
    let item = match crate::parked::bring_one(&folder, &conversation, id) {
        Ok(item) => item,
        Err(error) => {
            app.chat.error = Some(error);
            return Task::none();
        }
    };
    let quotes = app
        .chat
        .quotes
        .get(&session)
        .map_or(&[][..], |quotes| quotes.items.as_slice());
    let current =
        !app.chat.draft.trim().is_empty() || !app.chat.attachments.is_empty() || !quotes.is_empty();
    if current {
        if let Err(error) = save(
            &folder,
            &conversation,
            &app.chat.draft,
            &app.chat.attachments,
            quotes,
        ) {
            app.chat.error = Some(error);
            return Task::none();
        }
    }
    if let Err(error) = crate::parked::remove(&folder, &conversation, id) {
        app.chat.error = Some(error);
        return Task::none();
    }
    restore(app, session, item);
    app.chat.parked_open = false;
    Task::none()
}

fn waiting_toggle(app: &mut App, session: SessionId) {
    let quotes = app
        .chat
        .quotes
        .get(&session)
        .map_or(&[][..], |quotes| quotes.items.as_slice());
    let has_draft =
        !app.chat.draft.trim().is_empty() || !app.chat.attachments.is_empty() || !quotes.is_empty();
    let newest = app
        .chat
        .parked_waiting
        .get(&session)
        .and_then(|parked| parked.first())
        .cloned();
    if has_draft {
        app.chat.parked_waiting.entry(session).or_default().insert(
            0,
            crate::parked::ParkedMessage {
                id: format!("waiting-{}", crate::services::now_millis()),
                text: app.chat.draft.clone(),
                attachments: paths(&app.chat.attachments),
                quotes: quotes.to_vec(),
                missing_attachments: Vec::new(),
                parked_at: crate::services::now_millis().max(0) as u64,
            },
        );
    }
    let Some(item) = newest else {
        app.chat.set_draft("");
        app.chat.attachments.clear();
        if let Some(quotes) = app.chat.quotes.get_mut(&session) {
            quotes.clear();
        }
        return;
    };
    let index = usize::from(has_draft);
    app.chat
        .parked_waiting
        .entry(session)
        .or_default()
        .remove(index);
    app.chat.set_draft(&item.text);
    app.chat.attachments = item
        .attachments
        .into_iter()
        .filter(|path| dawsha_core::local_path::is_local(path) && path.is_file())
        .map(|path| crate::chat::ChatAttachment {
            path: path.to_string_lossy().into_owned(),
            image: None,
        })
        .collect();
    let quotes = app
        .chat
        .quotes
        .entry(session)
        .or_insert_with(|| crate::quotes::QuoteList::new(session));
    quotes.items = item.quotes;
}

/// Moves drafts held for a new session into its conversation file.
pub(super) fn migrate_waiting(
    app: &mut App,
    session: SessionId,
    conversation: &str,
) -> Result<(), String> {
    let Some(waiting) = app.chat.parked_waiting.get_mut(&session) else {
        return Ok(());
    };
    while let Some(item) = waiting.last() {
        crate::parked::park_with_quotes(
            &folder(),
            conversation,
            &item.text,
            &item.attachments,
            &item.quotes,
            item.parked_at,
        )?;
        waiting.pop();
    }
    app.chat.parked_waiting.remove(&session);
    Ok(())
}

/// Parks the draft; if the box was empty, restores the newest one. A nonempty draft swaps with it.
pub(super) fn toggle(app: &mut App) -> Task<Msg> {
    let Some(session) = app.chat.active_session() else {
        app.chat.error = Some("Open a session first.".into());
        return Task::none();
    };
    let Some(conversation) = key(app, session) else {
        waiting_toggle(app, session);
        app.chat.error = None;
        return Task::none();
    };
    let folder = folder();
    let quotes = app
        .chat
        .quotes
        .get(&session)
        .map_or(&[][..], |quotes| quotes.items.as_slice());
    let has_draft =
        !app.chat.draft.trim().is_empty() || !app.chat.attachments.is_empty() || !quotes.is_empty();
    let newest = match crate::parked::bring_newest(&folder, &conversation) {
        Ok(newest) => newest,
        Err(error) => {
            app.chat.error = Some(error);
            return Task::none();
        }
    };
    if has_draft {
        if let Err(error) = save(
            &folder,
            &conversation,
            &app.chat.draft,
            &app.chat.attachments,
            quotes,
        ) {
            app.chat.error = Some(error);
            return Task::none();
        }
    }
    let Some(item) = newest else {
        if has_draft {
            app.chat.set_draft("");
            app.chat.attachments.clear();
            if let Some(quotes) = app.chat.quotes.get_mut(&session) {
                quotes.clear();
            }
            app.chat.error = None;
        }
        return Task::none();
    };
    if let Err(error) = crate::parked::remove(&folder, &conversation, &item.id) {
        app.chat.error = Some(error);
        return Task::none();
    }
    app.chat.set_draft(&item.text);
    app.chat.attachments = item
        .attachments
        .iter()
        .map(|path| crate::chat::ChatAttachment {
            path: path.to_string_lossy().into_owned(),
            image: None,
        })
        .collect();
    let quotes = app
        .chat
        .quotes
        .entry(session)
        .or_insert_with(|| crate::quotes::QuoteList::new(session));
    quotes.items = item.quotes;
    app.chat.error = (!item.missing_attachments.is_empty()).then(|| {
        format!(
            "{} is no longer there.",
            item.missing_attachments.join(", ")
        )
    });
    Task::none()
}
