//! Saving, renaming and deleting a saved prompt, and putting one into the composer.

use super::{change_settings, composer_id, App, Msg};
use crate::saved_prompts::{
    name_from, name_problem, new_id, text_to_save, Ask, Dialog, SavedPrompt, PROMPTS_MAX,
};
use iced::Task;

/// Messages of saved prompts.
#[derive(Debug, Clone)]
pub enum SavedMsg {
    /// Name the text typed after `/save` in the composer.
    AskSave,
    AskRename(String),
    AskDelete(String),
    Name(String),
    Confirm,
    Cancel,
    /// Put the prompt's text in the composer.
    Use(String),
}

pub(super) fn apply(app: &mut App, message: SavedMsg) -> Task<Msg> {
    match message {
        SavedMsg::AskSave => ask_save(app),
        SavedMsg::AskRename(id) => {
            if let Some(prompt) = find(app, &id) {
                app.saved_dialog = Some(Dialog {
                    name: prompt.name.clone(),
                    ask: Ask::Rename { id },
                    error: None,
                });
            }
        }
        SavedMsg::AskDelete(id) => {
            if find(app, &id).is_some() {
                app.saved_dialog = Some(Dialog {
                    ask: Ask::Delete { id },
                    name: String::new(),
                    error: None,
                });
            }
        }
        SavedMsg::Name(name) => {
            if let Some(dialog) = &mut app.saved_dialog {
                dialog.name = name;
                dialog.error = None;
            }
        }
        SavedMsg::Confirm => confirm(app),
        SavedMsg::Cancel => app.saved_dialog = None,
        SavedMsg::Use(id) => {
            if let Some(text) = find(app, &id).map(|p| p.text.clone()) {
                app.chat.set_draft(&text);
                return iced::widget::operation::focus(composer_id(
                    app.chat
                        .active_session()
                        .unwrap_or(dawsha_core::ids::SessionId(0)),
                ));
            }
        }
    }
    Task::none()
}

fn find<'a>(app: &'a App, id: &str) -> Option<&'a SavedPrompt> {
    app.settings.saved_prompts.iter().find(|p| p.id == id)
}

fn ask_save(app: &mut App) {
    let draft = app.chat.draft.clone();
    let Some(text) = text_to_save(&draft) else {
        return;
    };
    if text.is_empty() {
        app.chat.error = Some("Type the prompt first, then put /save in front of it.".into());
        return;
    }
    if app.settings.saved_prompts.len() >= PROMPTS_MAX {
        app.chat.error = Some(format!("At most {PROMPTS_MAX} prompts can be saved."));
        return;
    }
    app.chat.error = None;
    app.saved_dialog = Some(Dialog {
        name: name_from(text),
        ask: Ask::Save { text: text.into() },
        error: None,
    });
}

fn confirm(app: &mut App) {
    let Some(mut dialog) = app.saved_dialog.take() else {
        return;
    };
    let list = &app.settings.saved_prompts;
    let except = match &dialog.ask {
        Ask::Rename { id } => Some(id.as_str()),
        _ => None,
    };
    if !matches!(dialog.ask, Ask::Delete { .. }) {
        if let Some(problem) = name_problem(&dialog.name, list, except) {
            dialog.error = Some(problem);
            app.saved_dialog = Some(dialog);
            return;
        }
    }
    let name = dialog.name.trim().to_string();
    match dialog.ask {
        Ask::Save { text } => {
            let now = std::time::UNIX_EPOCH
                .elapsed()
                .map_or(0, |since| since.as_millis());
            let id = new_id(list, now);
            app.chat.set_draft(&text);
            change_settings(app, |s| {
                s.saved_prompts.push(SavedPrompt { id, name, text })
            });
        }
        Ask::Rename { id } => change_settings(app, |s| {
            if let Some(prompt) = s.saved_prompts.iter_mut().find(|p| p.id == id) {
                prompt.name = name;
            }
        }),
        Ask::Delete { id } => change_settings(app, |s| s.saved_prompts.retain(|p| p.id != id)),
    }
}
