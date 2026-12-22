//! Settings access to the DevOps directory's detected provider accounts and saved tokens.

use crate::app::{App, Msg};
use crate::home_pr_load::{PullRequestHttp, TOKEN_FOLDER};
use crate::services::{usage_projects, Keystore};
use dawsha_devops::directory::{DevopsDirectory, ProjectEntry};
use dawsha_devops::model::{AccountStatus, ProviderKind};
use dawsha_devops::real::RealCli;
use dawsha_devops::tokens::DevopsTokens;
use iced::Task;
use std::path::Path;

/// A short-lived token draft whose debug output never contains its contents.
#[derive(Clone, Default, PartialEq, Eq)]
pub struct SecretToken(String);

impl SecretToken {
    /// Stores a token draft.
    pub fn new(value: String) -> Self {
        Self(value)
    }

    /// Removes and returns the token contents for a save task.
    pub fn take(&mut self) -> String {
        std::mem::take(&mut self.0)
    }

    /// Clears the token draft.
    pub fn clear(&mut self) {
        self.0.clear();
    }

    /// Clones the token draft for a masked input field.
    pub fn clone_value(&self) -> String {
        self.0.clone()
    }
}

impl std::fmt::Debug for SecretToken {
    fn fmt(&self, formatter: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        formatter.write_str("SecretToken([REDACTED])")
    }
}

/// The Settings card's provider statuses, masked token field, and named removal question.
#[derive(Debug, Default)]
pub struct State {
    /// Current provider account statuses.
    pub accounts: Vec<AccountStatus>,
    /// Error from the last account action.
    pub error: Option<String>,
    /// True while provider statuses or a token action are being checked.
    pub busy: bool,
    /// Account targeted by the masked token field.
    pub editing: Option<Target>,
    /// Masked token text, held only until a save request starts.
    pub token: SecretToken,
    /// Account waiting for named removal confirmation.
    pub confirm_remove: Option<Target>,
}

/// Starts a provider status read for the current project folders.
pub fn load(app: &mut App, check_again: bool) -> Task<Msg> {
    if app.devops_accounts.busy {
        return Task::none();
    }
    let Some(loc) = app.locations.accounts.as_ref() else {
        app.devops_accounts.error = Some("Could not find the Dawsha data folder.".to_string());
        return Task::none();
    };
    let user_data = loc.user_data.clone();
    let folders = app.settings.recent_folders.clone();
    app.devops_accounts.busy = true;
    Task::perform(
        async move { Ok(list(&user_data, &folders, check_again)) },
        Msg::DevopsAccountsLoaded,
    )
}

/// Starts checking and saving the masked token for the selected provider account.
pub fn save(app: &mut App) -> Task<Msg> {
    let Some(target) = app.devops_accounts.editing.take() else {
        return Task::none();
    };
    let token = app.devops_accounts.token.take();
    if token.trim().is_empty() || token.chars().any(char::is_whitespace) {
        app.devops_accounts.error =
            Some("Enter a personal access token without spaces.".to_string());
        app.devops_accounts.editing = Some(target);
        return Task::none();
    }
    let Some(loc) = app.locations.accounts.as_ref() else {
        app.devops_accounts.error = Some("Could not find the Dawsha data folder.".to_string());
        return Task::none();
    };
    let user_data = loc.user_data.clone();
    let folders = app.settings.recent_folders.clone();
    app.devops_accounts.busy = true;
    Task::perform(
        async move { save_token(&user_data, &folders, &target, &token) },
        Msg::DevopsTokenSaved,
    )
}

/// Starts removing the saved token after the window's confirmation dialog has been accepted.
pub fn remove(app: &mut App, target: Target) -> Task<Msg> {
    let Some(loc) = app.locations.accounts.as_ref() else {
        app.devops_accounts.error = Some("Could not find the Dawsha data folder.".to_string());
        return Task::none();
    };
    let user_data = loc.user_data.clone();
    let folders = app.settings.recent_folders.clone();
    app.devops_accounts.busy = true;
    Task::perform(
        async move { remove_token(&user_data, &folders, &target) },
        Msg::DevopsTokenRemoved,
    )
}

/// The scope used in status text and confirmation messages.
pub fn scope(target: &Target) -> String {
    target.org.as_ref().map_or_else(
        || target.host.clone(),
        |org| format!("{}/{}", target.host, org),
    )
}

/// A stable target for one account status.
pub fn target(status: &AccountStatus) -> Target {
    Target {
        provider: status.provider,
        host: status.host.clone(),
        org: status.org.clone(),
    }
}

/// A provider account identity used to target save and remove actions.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Target {
    /// The provider whose token is being managed.
    pub provider: ProviderKind,
    /// The host of the provider account.
    pub host: String,
    /// The Azure DevOps organization, when applicable.
    pub org: Option<String>,
}

/// Finds provider accounts among the supplied project folders.
pub fn list(user_data: &Path, folders: &[String], check_again: bool) -> Vec<AccountStatus> {
    with_directory(user_data, folders, |directory| {
        directory.accounts(check_again)
    })
}

/// Checks and saves a provider token. Errors come from the DevOps library and never contain the token.
pub fn save_token(
    user_data: &Path,
    folders: &[String],
    target: &Target,
    token: &str,
) -> Result<AccountStatus, String> {
    with_directory(user_data, folders, |directory| {
        directory
            .save_token(target.provider, &target.host, token, target.org.as_deref())
            .map_err(|error| error.message)
    })
}

/// Removes the saved token for a provider account and returns its CLI connection state.
pub fn remove_token(
    user_data: &Path,
    folders: &[String],
    target: &Target,
) -> Result<AccountStatus, String> {
    with_directory(user_data, folders, |directory| {
        directory
            .remove_token(target.provider, &target.host, target.org.as_deref())
            .map_err(|error| error.message)
    })
}

fn with_directory<T>(
    user_data: &Path,
    folders: &[String],
    run: impl FnOnce(&DevopsDirectory<'_, Keystore>) -> T,
) -> T {
    let keystore = Keystore::open(user_data);
    let tokens = DevopsTokens::new(user_data.join(TOKEN_FOLDER), &keystore);
    let http = PullRequestHttp;
    let cwd = folders.first().cloned().unwrap_or_default();
    let projects: Vec<ProjectEntry> = usage_projects(folders)
        .into_iter()
        .map(|project| ProjectEntry {
            id: project.id,
            name: project.name,
            folder: project.folder,
        })
        .collect();
    let directory = DevopsDirectory::new(&RealCli, &http, &tokens, projects, &cwd).with_env(
        std::env::var("GH_HOST").ok().as_deref(),
        std::env::var("DAWSHA_GH_COMMAND").ok().as_deref(),
    );
    run(&directory)
}
