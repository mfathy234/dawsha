//! Window-state tests for Connected accounts using fake provider snapshots.

use dawsha_desktop::connected_accounts_ui::{
    account_actions, account_line, account_name, apply, AccountAction, ConnectedAccountsMsg,
    ConnectedAccountsState,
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
        note: None,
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
        ConnectedAccountsMsg::TokenChanged(String::from("secret-value").into())
    ));
    assert_eq!(state.token_draft.expose(), "secret-value");
    assert!(!format!("{:?}", state.token_draft).contains("secret-value"));
    assert!(!format!(
        "{:?}",
        ConnectedAccountsMsg::TokenChanged(String::from("secret-value").into())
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
fn a_missing_saved_folder_is_skipped_and_named() {
    let folder = temporary_folder();
    let nested = folder.join("nested");
    fs::create_dir_all(&nested).expect("create nested temp folder");
    let requested = nested.join("..").to_string_lossy().into_owned();
    let missing = folder.join("missing").to_string_lossy().into_owned();
    let resolved = dawsha_desktop::delivery_load::canonical_devops_folders(&[missing, requested]);
    let canonical = folder.canonicalize().expect("canonical test folder");
    let canonical = canonical.to_string_lossy().into_owned();
    let plain = canonical.strip_prefix("\\\\?\\").unwrap_or(&canonical);
    assert_eq!(resolved.found, vec![plain.to_string()]);
    assert_eq!(resolved.skipped, vec!["missing".to_string()]);
    assert!(resolved.note().is_some_and(|note| note.contains("missing")));
    fs::remove_dir_all(folder).expect("remove isolated accounts folder");
}

#[test]
fn a_failed_token_save_keeps_the_form_and_the_text() {
    let mut state = ConnectedAccountsState {
        request: 3,
        ..ConnectedAccountsState::default()
    };
    apply(&mut state, 3, ConnectedAccountsMsg::UseToken(account()));
    apply(
        &mut state,
        3,
        ConnectedAccountsMsg::TokenChanged(String::from("typed-token").into()),
    );
    apply(
        &mut state,
        3,
        ConnectedAccountsMsg::TokenSaved {
            request: 3,
            result: Err("The provider refused it.".into()),
        },
    );
    assert!(state.token_account.is_some());
    assert_eq!(state.token_draft.expose(), "typed-token");
    assert_eq!(state.error.as_deref(), Some("The provider refused it."));
    state.token_draft.clear();
    assert!(state.token_draft.is_empty());
}

#[test]
fn each_account_has_one_main_action_and_a_working_token_offers_no_other() {
    let working = AccountStatus {
        via: Some(Via::Token),
        ..account()
    };
    assert_eq!(
        account_actions(&working),
        (None, vec![AccountAction::RemoveToken])
    );
    let signed_out = AccountStatus {
        state: AccountState::SignedOut,
        command: Some("az login".into()),
        has_token: false,
        ..account()
    };
    assert_eq!(
        account_actions(&signed_out),
        (
            Some(AccountAction::CopyCommand),
            vec![AccountAction::UseToken]
        )
    );
    let bad = AccountStatus {
        invalid_token: true,
        ..account()
    };
    assert_eq!(
        account_actions(&bad),
        (
            Some(AccountAction::UseToken),
            vec![AccountAction::RemoveToken]
        )
    );
}
