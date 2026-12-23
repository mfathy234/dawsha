//! Runs Connected accounts reads and token changes away from the window thread.

use super::{App, Msg};
use crate::connected_accounts_ui::{self as ui_state, ConnectedAccountsMsg as Message};
use crate::delivery_load::{devops_remove_token, devops_save_token, devops_snapshot};
use iced::Task;
use std::path::PathBuf;

fn inputs(app: &App) -> (Option<PathBuf>, Vec<String>) {
    let user_data = app
        .locations
        .accounts
        .as_ref()
        .map(|locations| locations.user_data.clone());
    let mut folders = app.settings.recent_folders.clone();
    if let Some(folder) = app.settings.folder.as_ref() {
        if !folders.iter().any(|value| value == folder) {
            folders.insert(0, folder.clone());
        }
    }
    (user_data, folders)
}

fn start_request(app: &mut App) -> u64 {
    app.connected_accounts.request = app.connected_accounts.request.saturating_add(1);
    app.connected_accounts.busy = true;
    app.connected_accounts.request
}

fn refresh(app: &mut App) -> Task<Msg> {
    if app.connected_accounts.busy {
        return Task::none();
    }
    let request = start_request(app);
    app.connected_accounts.error = None;
    let (user_data, folders) = inputs(app);
    crate::work::perform(
        async move { devops_snapshot(user_data.as_deref(), &folders) },
        move |result| Msg::ConnectedAccounts(Message::Loaded { request, result }),
    )
}

/// Loads current account statuses when Settings opens.
pub(super) fn open(app: &mut App) -> Task<Msg> {
    refresh(app)
}

fn save_token(app: &mut App) -> Task<Msg> {
    if app.connected_accounts.busy {
        return Task::none();
    }
    let Some(account) = app.connected_accounts.token_account.clone() else {
        return Task::none();
    };
    let token = app.connected_accounts.token_draft.clone();
    if token.expose().trim().is_empty() || token.expose().trim().chars().any(char::is_whitespace) {
        app.connected_accounts.error = Some("Enter a personal access token without spaces.".into());
        return Task::none();
    }
    let request = start_request(app);
    let (user_data, folders) = inputs(app);
    crate::work::perform(
        async move { devops_save_token(user_data.as_deref(), &folders, &account, token.expose()) },
        move |result| Msg::ConnectedAccounts(Message::TokenSaved { request, result }),
    )
}

fn remove_token(app: &mut App) -> Task<Msg> {
    if app.connected_accounts.busy {
        return Task::none();
    }
    let Some(account) = app.connected_accounts.remove_account.clone() else {
        return Task::none();
    };
    let request = start_request(app);
    let (user_data, folders) = inputs(app);
    crate::work::perform(
        async move { devops_remove_token(user_data.as_deref(), &folders, &account) },
        move |result| Msg::ConnectedAccounts(Message::TokenRemoved { request, result }),
    )
}

/// Applies one account screen action and starts provider work on a background task.
pub(super) fn update(app: &mut App, message: Message) -> Task<Msg> {
    match message {
        Message::Refresh => return refresh(app),
        Message::SaveToken => return save_token(app),
        Message::ConfirmRemove => return remove_token(app),
        Message::CopyCommand(command) => return iced::clipboard::write(command),
        Message::ShowProject { id, show } => {
            crate::app::change_settings(app, |settings| {
                settings.devops_hidden_project_ids = if show {
                    settings
                        .devops_hidden_project_ids
                        .iter()
                        .filter(|hidden| *hidden != &id)
                        .cloned()
                        .collect()
                } else if settings.devops_hidden_project_ids.contains(&id) {
                    settings.devops_hidden_project_ids.clone()
                } else {
                    let mut hidden = settings.devops_hidden_project_ids.clone();
                    hidden.push(id);
                    hidden
                };
            });
        }
        Message::Loaded { request, result } => {
            ui_state::apply(
                &mut app.connected_accounts,
                request,
                Message::Loaded { request, result },
            );
        }
        result @ Message::TokenSaved { .. } | result @ Message::TokenRemoved { .. } => {
            let current_request = app.connected_accounts.request;
            ui_state::apply(&mut app.connected_accounts, current_request, result);
        }
        other => {
            let current_request = app.connected_accounts.request;
            ui_state::apply(&mut app.connected_accounts, current_request, other);
        }
    }
    Task::none()
}
