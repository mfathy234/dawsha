//! Window-state tests for Connected accounts using fake provider snapshots.

use dawsha_desktop::connected_accounts_ui::{
    account_line, account_name, apply, ConnectedAccountsMsg, ConnectedAccountsState,
};
use dawsha_desktop::delivery_load::DevopsSnapshot;
use dawsha_desktop::settings;
use dawsha_devops::directory::DevopsProject;
use dawsha_devops::model::{AccountState, AccountStatus, ProviderKind, Via};
use std::fs;
use std::sync::atomic::{AtomicUsize, Ordering};

static NEXT_FOLDER: AtomicUsize = AtomicUsize::new(1);

fn temporary_folder() -> std::path::PathBuf {
    let folder = std::env::temp_dir().join(format!(
        "dawsha-connected-accounts-{}-{}",
        std::process::id(),
        NEXT_FOLDER.fetch_add(1, Ordering::Relaxed)
    ));
    fs::create_dir_all(&folder).expect("create isolated accounts folder");
    folder
}

fn account() -> AccountStatus {
    AccountStatus {
        provider: ProviderKind::Azure,
        host: "dev.azure.com".into(),
        org: Some("Northwind".into()),
        state: AccountState::Connected,
        account: Some("نور".into()),
        via: Some(Via::Cli),
        command: None,
        has_token: true,
        invalid_token: false,
    }
}

#[test]
fn snapshot_and_account_messages_update_status_token_and_removal_view_state() {
    let folder = temporary_folder();
    let mut state = ConnectedAccountsState {
        request: 8,
        busy: true,
        ..ConnectedAccountsState::default()
    };
    let snapshot = DevopsSnapshot {
        accounts: vec![account()],
        projects: vec![DevopsProject {
            id: "project-1".into(),
            name: "Northwind App".into(),
            provider: Some(ProviderKind::Azure),
            host: Some("dev.azure.com".into()),
            org: Some("Northwind".into()),
        }],
    };
    assert!(apply(
        &mut state,
        8,
        ConnectedAccountsMsg::Loaded {
            request: 8,
            result: Ok(snapshot)
        }
    ));
    let shown = state
        .snapshot
        .as_ref()
        .and_then(|value| value.accounts.first())
        .map(account_line);
    assert_eq!(shown.as_deref(), Some("Connected: نور using CLI sign-in"));
    assert_eq!(account_name(&account()), "dev.azure.com / Northwind");
    assert_eq!(
        state
            .snapshot
            .as_ref()
            .map(|value| value.projects[0].name.as_str()),
        Some("Northwind App")
    );

    assert!(apply(
        &mut state,
        8,
        ConnectedAccountsMsg::UseToken(account())
    ));
    assert!(apply(
        &mut state,
        8,
        ConnectedAccountsMsg::TokenChanged("secret-value".into())
    ));
    assert_eq!(state.token_draft, "secret-value");
    assert!(!format!(
        "{:?}",
        ConnectedAccountsMsg::TokenChanged("secret-value".into())
    )
    .contains("secret-value"));
    assert!(apply(
        &mut state,
        8,
        ConnectedAccountsMsg::AskRemove(account())
    ));
    assert_eq!(
        state.remove_account.as_ref().map(account_name).as_deref(),
        Some("dev.azure.com / Northwind")
    );

    let mut prefs = settings::Settings::default();
    prefs.devops_hidden_project_ids.push("project-1".into());
    let (loaded, warnings) = settings::parse(&settings::to_json(&prefs));
    assert!(warnings.is_empty());
    assert_eq!(loaded.devops_hidden_project_ids, vec!["project-1"]);
    fs::remove_dir_all(folder).expect("remove isolated accounts folder");
}

#[test]
fn late_account_snapshot_is_ignored_after_a_new_check_starts() {
    let folder = temporary_folder();
    let mut state = ConnectedAccountsState {
        request: 9,
        busy: true,
        ..ConnectedAccountsState::default()
    };
    assert!(!apply(
        &mut state,
        9,
        ConnectedAccountsMsg::Loaded {
            request: 8,
            result: Ok(DevopsSnapshot::default())
        }
    ));
    assert!(state.busy);
    assert!(state.snapshot.is_none());
    fs::remove_dir_all(folder).expect("remove isolated accounts folder");
}

#[test]
fn project_visibility_message_updates_persisted_window_settings() {
    let folder = temporary_folder();
    let mut app = dawsha_desktop::app::App::new(None, String::new(), settings::Settings::default());
    drop(dawsha_desktop::app::update(
        &mut app,
        dawsha_desktop::app::Msg::ConnectedAccounts(ConnectedAccountsMsg::ShowProject {
            id: "project-1".into(),
            show: false,
        }),
    ));
    assert_eq!(app.settings.devops_hidden_project_ids, vec!["project-1"]);
    drop(dawsha_desktop::app::update(
        &mut app,
        dawsha_desktop::app::Msg::ConnectedAccounts(ConnectedAccountsMsg::ShowProject {
            id: "project-1".into(),
            show: true,
        }),
    ));
    assert!(app.settings.devops_hidden_project_ids.is_empty());
    fs::remove_dir_all(folder).expect("remove isolated accounts folder");
}

#[test]
fn saved_project_roots_are_canonicalized_and_missing_paths_are_reported() {
    let folder = temporary_folder();
    let nested = folder.join("nested");
    fs::create_dir_all(&nested).expect("create nested temp folder");
    let requested = nested.join("..").to_string_lossy().into_owned();
    let resolved = dawsha_desktop::delivery_load::canonical_devops_folders(&[requested])
        .expect("resolve saved folder");
    let canonical = folder.canonicalize().expect("canonical test folder");
    let canonical = canonical.to_string_lossy().into_owned();
    let plain = canonical.strip_prefix("\\\\?\\").unwrap_or(&canonical);
    assert_eq!(resolved, vec![plain.to_string()]);
    assert!(dawsha_desktop::delivery_load::canonical_devops_folders(&[])
        .expect("empty project list")
        .is_empty());
    let missing = folder.join("missing").to_string_lossy().into_owned();
    assert!(dawsha_desktop::delivery_load::canonical_devops_folders(&[missing]).is_err());
    fs::remove_dir_all(folder).expect("remove isolated accounts folder");
}
