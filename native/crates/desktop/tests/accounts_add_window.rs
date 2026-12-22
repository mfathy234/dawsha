//! Window-message tests for the Accounts tab's add and cancel flow.

use dawsha_accounts::{
    AccountVault, AccountsService, AccountsServiceDeps, Cipher, FileCredentialStore, HttpReply,
    HttpRequest, HttpSend,
};
use dawsha_desktop::accounts_worker::AccountsWorker;
use dawsha_desktop::agent_accounts::AccountKind;
use dawsha_desktop::app::{update, App, Msg};
use dawsha_desktop::panel::PanelTab;
use dawsha_desktop::services::{AccountOp, AccountsLocations, Clock, Locations};
use dawsha_desktop::settings::Settings;
use std::fs;
use std::path::{Path, PathBuf};
use std::sync::Arc;
use std::time::Duration;

#[test]
fn connected_accounts_messages_update_settings_view_and_named_removal_dialog() {
    use dawsha_devops::model::{AccountState, AccountStatus, ProviderKind};

    let root = scratch();
    let mut app = App::new(None, String::new(), Settings::default());
    app.locations.accounts = Some(test_locations(&root));
    let mut status = AccountStatus::base(
        ProviderKind::Github,
        "github.com",
        None,
        AccountState::Connected,
    );
    status.account = Some("dawsha-test-user".to_string());
    status.has_token = true;

    let _ = update(&mut app, Msg::DevopsAccountsLoaded(Ok(vec![status])));
    assert_eq!(app.devops_accounts.accounts.len(), 1);
    assert_eq!(
        app.devops_accounts.accounts[0].account.as_deref(),
        Some("dawsha-test-user")
    );
    let _view = dawsha_desktop::view::view(&app, iced::window::Id::unique());
    drop(_view);

    let target = dawsha_desktop::devops_accounts::target(&app.devops_accounts.accounts[0]);
    let _ = update(&mut app, Msg::AskRemoveDevopsToken(target.clone()));
    assert_eq!(app.devops_accounts.confirm_remove, Some(target));
    let _dialog_view = dawsha_desktop::view::view(&app, iced::window::Id::unique());
    drop(_dialog_view);

    let _ = update(&mut app, Msg::CancelRemoveDevopsToken);
    assert!(app.devops_accounts.confirm_remove.is_none());
    let _ = fs::remove_dir_all(root);
}

#[test]
fn limit_warning_migration_and_account_suggestion_are_reachable_from_the_window() {
    let root = scratch();
    let mut app = App::new(None, String::new(), Settings::default());
    app.settings_file = Some(root.join("settings.json"));
    let legacy = serde_json::json!({
        "claude:five_hour": { "resetsAt": 1_900_000_000_000_i64, "threshold": 80 }
    });
    let _ = update(&mut app, Msg::MigrateLimitWarned(legacy));
    assert!(app
        .settings
        .warned_usage_windows
        .contains_key("claude:five_hour"));
    let saved = fs::read_to_string(app.settings_file.as_ref().expect("temporary settings path"))
        .expect("migrated settings are saved");
    let (reloaded, _) = dawsha_desktop::settings::parse(&saved);
    assert!(reloaded
        .warned_usage_windows
        .contains_key("claude:five_hour"));

    let _ = update(
        &mut app,
        Msg::LimitWarning("Claude's 5-hour limit is at 84%. Sessions keep running.".into()),
    );
    assert!(app
        .limit_warning
        .as_deref()
        .is_some_and(|message| message.contains("84%")));
    let _warning_view = dawsha_desktop::view::view(&app, iced::window::Id::unique());
    drop(_warning_view);

    let suggestion = dawsha_accounts::RotationDecision {
        action: dawsha_accounts::RotationAction::Suggest,
        from_id: "1111111111111111".into(),
        to_id: "2222222222222222".into(),
        window_key: "five_hour".into(),
        percent: 91.0,
        resets_at: Some(1_900_000_000_000),
        message: "Work is at 91% of its 5-hour limit. Personal has the most room (4% used).".into(),
    };
    let _ = update(&mut app, Msg::AccountSuggestion(suggestion.clone()));
    assert_eq!(app.account_suggestion, Some(suggestion));
    let _suggestion_view = dawsha_desktop::view::view(&app, iced::window::Id::unique());
    drop(_suggestion_view);

    let _ = update(&mut app, Msg::UseSuggestedAccount);
    assert_eq!(
        app.panel
            .accounts
            .confirm
            .as_ref()
            .map(|confirm| &confirm.op),
        Some(&dawsha_desktop::services::AccountOp::Switch(
            "2222222222222222".into()
        ))
    );
}

#[test]
fn account_refresh_emits_limit_warning_and_one_switch_suggestion_in_the_window() {
    let now = dawsha_desktop::services::now_millis();
    let hot = dawsha_accounts::LimitEntry {
        at: now,
        windows: vec![dawsha_accounts::LimitWindow {
            key: "five_hour".into(),
            label: "5-hour".into(),
            percent: 96.0,
            resets_at: Some(now + 3_600_000),
        }],
    };
    let active = dawsha_accounts::Account {
        id: "1111111111111111".into(),
        email: "work@example.test".into(),
        organization_name: None,
        organization_id: None,
        plan: None,
        label: "Work".into(),
        color: "blue".into(),
        enabled: true,
        added_at: now - 10,
        last_used_at: None,
        limits: Some(hot.clone()),
        needs_login: false,
    };
    let target = dawsha_accounts::Account {
        id: "2222222222222222".into(),
        email: "personal@example.test".into(),
        organization_name: None,
        organization_id: None,
        plan: None,
        label: "Personal".into(),
        color: "violet".into(),
        enabled: true,
        added_at: now - 5,
        last_used_at: None,
        limits: None,
        needs_login: false,
    };
    let report = dawsha_accounts::AccountsReport {
        available: true,
        reason: None,
        accounts: vec![active, target],
        active_id: Some("1111111111111111".into()),
        live: None,
        active_since: now - 10,
        pending_add: None,
    };
    let update_result = dawsha_desktop::services::AccountsUpdate {
        view: dawsha_desktop::accounts_view::AccountsView::build(&report, now),
        message: None,
        claude_limits: Some(hot),
        report: Some(report.clone()),
    };
    let mut app = App::new(None, String::new(), Settings::default());

    let _ = update(&mut app, Msg::AccountsUpdated(Ok(update_result)));

    assert!(app
        .limit_warning
        .as_deref()
        .is_some_and(|message| message.contains("96%")));
    assert_eq!(
        app.account_suggestion
            .as_ref()
            .map(|decision| decision.to_id.as_str()),
        Some("2222222222222222")
    );
    assert!(app
        .settings
        .warned_usage_windows
        .contains_key("claude:five_hour"));
    let _window = dawsha_desktop::view::view(&app, iced::window::Id::unique());
    drop(_window);

    let second = dawsha_desktop::services::AccountsUpdate {
        view: dawsha_desktop::accounts_view::AccountsView::build(&report, now),
        message: None,
        claude_limits: Some(dawsha_accounts::LimitEntry {
            at: now,
            windows: vec![dawsha_accounts::LimitWindow {
                key: "five_hour".into(),
                label: "5-hour".into(),
                percent: 96.0,
                resets_at: Some(now + 3_600_000),
            }],
        }),
        report: Some(report.clone()),
    };
    let _ = update(&mut app, Msg::AccountsUpdated(Ok(second)));
    assert!(
        app.account_suggestion.is_some(),
        "the same account window keeps its existing suggestion"
    );
    assert!(app
        .settings
        .warned_usage_windows
        .contains_key("claude:five_hour"));
    let _ = update(&mut app, Msg::AccountSuggestionDismissed);
    let repeated = dawsha_desktop::services::AccountsUpdate {
        view: dawsha_desktop::accounts_view::AccountsView::build(&report, now),
        message: None,
        claude_limits: report.accounts[0].limits.clone(),
        report: Some(report),
    };
    let _ = update(&mut app, Msg::AccountsUpdated(Ok(repeated)));
    assert!(app.account_suggestion.is_none());
}

#[test]
fn add_account_confirmation_opens_and_cancel_closes_the_named_dialog() {
    let mut app = App::new(None, String::new(), Settings::default());

    let _ = update(&mut app, Msg::AskAddAccount(None));
    assert!(app.panel.accounts.confirm_add);

    let _ = update(&mut app, Msg::CancelAccount);
    assert!(!app.panel.accounts.confirm_add);
}

#[test]
fn update_login_confirmation_keeps_the_target_account_id_until_begin_add() {
    let mut app = App::new(None, String::new(), Settings::default());

    let _ = update(
        &mut app,
        Msg::AskAddAccount(Some("1111111111111111".to_string())),
    );
    assert!(app.panel.accounts.confirm_add);
    assert_eq!(
        app.panel.accounts.add_replace_id.as_deref(),
        Some("1111111111111111")
    );

    let _ = update(&mut app, Msg::CancelAccount);
    assert!(!app.panel.accounts.confirm_add);
    assert!(app.panel.accounts.add_replace_id.is_none());
}

#[derive(Clone)]
struct TestCipher;

impl Cipher for TestCipher {
    fn available(&self) -> bool {
        true
    }

    fn encrypt(&self, plaintext: &[u8]) -> Result<Vec<u8>, String> {
        Ok(plaintext.to_vec())
    }

    fn decrypt(&self, ciphertext: &[u8]) -> Result<Vec<u8>, String> {
        Ok(ciphertext.to_vec())
    }
}

#[derive(Clone)]
struct NoHttp;

impl HttpSend for NoHttp {
    fn send(&self, _request: &HttpRequest) -> Option<HttpReply> {
        None
    }
}

fn scratch() -> PathBuf {
    let test_name = std::thread::current()
        .name()
        .unwrap_or("window-test")
        .chars()
        .map(|character| {
            if character.is_ascii_alphanumeric() {
                character
            } else {
                '-'
            }
        })
        .collect::<String>();
    let root = std::env::temp_dir().join(format!(
        "dawsha-accounts-window-{}-{test_name}",
        std::process::id(),
    ));
    let _ = fs::remove_dir_all(&root);
    fs::create_dir_all(&root).expect("create isolated test folder");
    root
}

fn test_locations(root: &Path) -> AccountsLocations {
    AccountsLocations {
        login: dawsha_accounts::login_paths(root, None, None),
        user_data: root.join("data"),
        api_base: None,
        codex_auth: Some(root.join(".codex").join("auth.json")),
        agy_accounts: Some(root.join(".gemini").join("google_accounts.json")),
    }
}

fn base64_url(bytes: &[u8]) -> String {
    let alphabet = b"ABCDEFGHIJKLMNOPQRSTUVWXYZabcdefghijklmnopqrstuvwxyz0123456789-_";
    let mut output = String::new();
    for chunk in bytes.chunks(3) {
        let first = u32::from(chunk[0]);
        let second = u32::from(chunk.get(1).copied().unwrap_or(0));
        let third = u32::from(chunk.get(2).copied().unwrap_or(0));
        let block = (first << 16) | (second << 8) | third;
        let count = chunk.len() + 1;
        for index in 0..count {
            let shift = 18_u32.saturating_sub(u32::try_from(index).unwrap_or(0) * 6);
            let digit = usize::try_from((block >> shift) & 63).expect("base64 digit");
            output.push(char::from(alphabet[digit]));
        }
    }
    output
}

fn test_service(loc: &AccountsLocations, clock: Clock) -> AccountsService<TestCipher, NoHttp> {
    AccountsService::new(AccountsServiceDeps {
        vault: AccountVault::new(&loc.user_data.join("accounts"), TestCipher),
        store: Box::new(FileCredentialStore::new(&loc.login.credentials)),
        paths: loc.login.clone(),
        unsupported: None,
        usage: Some(NoHttp),
        api_base: None,
        now: Box::new(move || clock()),
    })
}

fn wait_for_reply(app: &mut App) {
    for _ in 0..2_000 {
        if let Some(reply) = app.accounts.poll().into_iter().next() {
            let _ = update(app, Msg::AccountsUpdated(reply));
            app.panel.accounts.busy = app.accounts.busy();
            return;
        }
        std::thread::sleep(Duration::from_millis(5));
    }
    panic!(
        "The temporary account worker did not reply (busy: {}).",
        app.accounts.busy()
    );
}

#[test]
fn metadata_messages_update_name_colour_enabled_state_and_order_in_the_window_view() {
    let root = scratch();
    let loc = test_locations(&root);
    let vault = loc.user_data.join("accounts");
    fs::create_dir_all(&vault).expect("create test vault");
    fs::write(
        vault.join("index.json"),
        r#"{"version":1,"accounts":[{"id":"1111111111111111","email":"one@example.test","label":"One","color":"blue","enabled":true,"addedAt":1},{"id":"2222222222222222","email":"two@example.test","label":"Two","color":"rose","enabled":true,"addedAt":2}]}"#,
    )
    .expect("write fake account index");
    fs::create_dir_all(
        loc.login
            .config_json
            .parent()
            .expect("Claude config parent"),
    )
    .expect("create Claude config folder");
    fs::write(
        &loc.login.config_json,
        r#"{"oauthAccount":{"emailAddress":"claude@example.test","organizationType":"team"}}"#,
    )
    .expect("write fake Claude identity");
    fs::create_dir_all(
        loc.codex_auth
            .as_ref()
            .expect("Codex auth path")
            .parent()
            .expect("Codex folder"),
    )
    .expect("create Codex config folder");
    let claims = serde_json::json!({
        "email": "codex@example.test",
        "https://api.openai.com/auth": {"chatgpt_plan_type": "plus"}
    });
    let token = format!(
        "header.{}.signature",
        base64_url(claims.to_string().as_bytes())
    );
    fs::write(
        loc.codex_auth.as_ref().expect("Codex auth path"),
        serde_json::json!({"tokens":{"id_token":token}}).to_string(),
    )
    .expect("write fake Codex identity");
    fs::create_dir_all(
        loc.agy_accounts
            .as_ref()
            .expect("Antigravity account path")
            .parent()
            .expect("Antigravity folder"),
    )
    .expect("create Antigravity config folder");
    fs::write(
        loc.agy_accounts.as_ref().expect("Antigravity account path"),
        r#"{"active":"agy@example.test"}"#,
    )
    .expect("write fake Antigravity identity");

    let clock: Clock = Arc::new(|| 1_000);
    let worker_clock = Arc::clone(&clock);
    let worker = AccountsWorker::spawn(worker_clock, move |locations, clock| {
        test_service(locations, clock)
    });
    let mut app = App::new(None, String::new(), Settings::default());
    app.accounts = worker;
    app.locations = Locations {
        accounts: Some(loc.clone()),
        ..Locations::default()
    };
    app.panel.open = true;
    let _ = update(&mut app, Msg::SelectTab(PanelTab::Accounts));
    assert!(app.accounts.busy(), "opening Accounts submits a refresh");
    wait_for_reply(&mut app);
    assert_eq!(
        app.panel.accounts.view.as_ref().map(|view| view.rows.len()),
        Some(2)
    );
    let agents = &app
        .panel
        .accounts
        .view
        .as_ref()
        .expect("loaded account view")
        .agent_accounts;
    assert_eq!(agents.claude.email.as_deref(), Some("claude@example.test"));
    assert_eq!(agents.claude.plan.as_deref(), Some("Team"));
    assert_eq!(agents.codex.email.as_deref(), Some("codex@example.test"));
    assert_eq!(agents.codex.plan.as_deref(), Some("Plus"));
    assert_eq!(agents.agy.email.as_deref(), Some("agy@example.test"));
    assert_eq!(agents.agy.kind, AccountKind::Account);

    let _ = update(
        &mut app,
        Msg::EditAccountLabel(Some("1111111111111111".to_string())),
    );
    let _ = update(&mut app, Msg::AccountLabelDraft("حساب العمل".to_string()));
    assert_eq!(app.panel.accounts.editing_label, "حساب العمل");
    let _ = update(&mut app, Msg::SaveAccountLabel);
    wait_for_reply(&mut app);
    let _ = update(
        &mut app,
        Msg::AccountAction(AccountOp::Update {
            id: "1111111111111111".to_string(),
            label: None,
            color: Some("teal".to_string()),
            enabled: Some(false),
        }),
    );
    wait_for_reply(&mut app);
    let _ = update(
        &mut app,
        Msg::AccountAction(AccountOp::Reorder(vec![
            "2222222222222222".to_string(),
            "1111111111111111".to_string(),
        ])),
    );
    wait_for_reply(&mut app);

    let rows = &app.panel.accounts.view.as_ref().expect("window view").rows;
    assert_eq!(rows[0].id, "2222222222222222");
    assert_eq!(rows[1].label, "حساب العمل");
    assert_eq!(rows[1].color, "teal");
    assert!(!rows[1].enabled);

    let _ = fs::remove_dir_all(root);
}

#[test]
fn confirming_add_queues_begin_and_cancel_clears_the_follow_up_launch() {
    let mut app = App::new(None, String::new(), Settings::default());

    let _ = update(&mut app, Msg::ConfirmAddAccount);
    assert!(!app.panel.accounts.confirm_add);
    assert!(app.panel.accounts.open_login_after_add);
    assert!(app.panel.accounts.busy);

    let _ = update(&mut app, Msg::CancelAddAccount);
    assert!(!app.panel.accounts.open_login_after_add);
}
