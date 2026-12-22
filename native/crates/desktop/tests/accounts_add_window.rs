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

    let _ = update(&mut app, Msg::AccountsUpdated(0, Ok(update_result)));
    let _ = update(
        &mut app,
        Msg::LimitWarningsPlanned(Some(dawsha_system::LimitWarningPlan {
            warned: std::collections::BTreeMap::from([(
                "claude:five_hour".into(),
                dawsha_system::WarnedWindow {
                    resets_at: Some(now + 3_600_000),
                    threshold: 95,
                },
            )]),
            deliveries: vec![dawsha_system::LimitDelivery::Toast(
                "Claude's 5-hour limit is at 96%. Sessions keep running.".into(),
            )],
        })),
    );
    let _ = update(
        &mut app,
        Msg::LimitWarningsDelivered(Ok(vec![
            "Claude's 5-hour limit is at 96%. Sessions keep running.".into(),
        ])),
    );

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
    let _ = update(&mut app, Msg::AccountsUpdated(0, Ok(second)));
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
    let _ = update(&mut app, Msg::AccountsUpdated(0, Ok(repeated)));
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
        let replies = app.accounts.poll();
        if !replies.is_empty() {
            for (request_id, reply) in replies {
                let _ = update(app, Msg::AccountsUpdated(request_id, reply));
            }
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
    let worker = AccountsWorker::spawn(worker_clock, None, move |locations, clock| {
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
        Msg::AccountDragStart("1111111111111111".to_string()),
    );
    let _ = update(
        &mut app,
        Msg::AccountDragOver("2222222222222222".to_string()),
    );
    let _ = update(&mut app, Msg::AccountDragFinish);
    wait_for_reply(&mut app);

    let rows = &app.panel.accounts.view.as_ref().expect("window view").rows;
    assert_eq!(rows[0].id, "2222222222222222");
    assert_eq!(rows[1].label, "حساب العمل");
    assert_eq!(rows[1].color, "teal");
    assert!(!rows[1].enabled);

    let account_id = rows[1].id.clone();
    app.panel
        .accounts
        .view
        .as_mut()
        .expect("window account view")
        .rows[1]
        .needs_login = true;
    let _ = update(&mut app, Msg::AccountMenu(Some(account_id.clone())));
    let menu = dawsha_desktop::view::view(&app, iced::window::Id::unique());
    drop(menu);
    let _ = update(&mut app, Msg::AskAddAccount(Some(account_id.clone())));
    assert!(app.panel.accounts.confirm_add);
    assert_eq!(
        app.panel.accounts.add_replace_id.as_deref(),
        Some(account_id.as_str())
    );

    let _ = fs::remove_dir_all(root);
}

#[test]
fn confirming_add_queues_begin_and_cancel_clears_the_follow_up_launch() {
    let mut app = App::new(None, String::new(), Settings::default());

    let _ = update(&mut app, Msg::ConfirmAddAccount);
    assert!(!app.panel.accounts.confirm_add);
    assert!(app.panel.accounts.open_login_after_add.is_some());
    assert!(app.panel.accounts.busy);

    let _ = update(&mut app, Msg::CancelAddAccount);
    assert!(app.panel.accounts.open_login_after_add.is_none());
}

#[test]
fn unrelated_account_replies_do_not_consume_the_begin_add_launch_request() {
    let mut app = App::new(None, String::new(), Settings::default());
    let _ = update(&mut app, Msg::ConfirmAddAccount);
    let request_id = app
        .panel
        .accounts
        .open_login_after_add
        .expect("accepted begin-add request id");

    let _ = update(
        &mut app,
        Msg::AccountsUpdated(request_id + 1, Err("unrelated read failed".into())),
    );
    assert_eq!(app.panel.accounts.open_login_after_add, Some(request_id));

    let _ = update(
        &mut app,
        Msg::AccountsUpdated(request_id, Err("begin add failed".into())),
    );
    assert!(app.panel.accounts.open_login_after_add.is_none());
}

#[test]
fn a_busy_account_read_does_not_arm_the_add_login_follow_up() {
    let root = scratch();
    let mut app = App::new(None, String::new(), Settings::default());
    app.locations.accounts = Some(test_locations(&root));
    app.accounts
        .submit(
            app.locations.accounts.clone(),
            dawsha_desktop::accounts_worker::AccountsJob::Refresh { force: false },
        )
        .expect("queue the outstanding read");
    app.panel.accounts.busy = true;

    let _ = update(&mut app, Msg::ConfirmAddAccount);

    assert!(app.panel.accounts.open_login_after_add.is_none());
    assert!(app.panel.accounts.busy);
    let _ = fs::remove_dir_all(root);
}

#[test]
fn the_window_worker_finishes_a_new_login_after_begin_add() {
    let root = scratch();
    let loc = test_locations(&root);
    fs::create_dir_all(loc.login.config_json.parent().expect("config parent"))
        .expect("config folder");
    fs::create_dir_all(loc.login.credentials.parent().expect("credentials parent"))
        .expect("credentials folder");
    fs::write(
        &loc.login.config_json,
        r#"{"oauthAccount":{"emailAddress":"old@example.test","organizationType":"team"}}"#,
    )
    .expect("old identity");
    fs::write(
        &loc.login.credentials,
        r#"{"claudeAiOauth":{"accessToken":"old-access","refreshToken":"old-refresh","expiresAt":9999999999999}}"#,
    )
    .expect("old credentials");
    let clock: Clock = Arc::new(|| 1_000);
    let worker_clock = Arc::clone(&clock);
    let worker = AccountsWorker::spawn(worker_clock, None, move |locations, clock| {
        test_service(locations, clock)
    });
    let mut app = App::new(None, String::new(), Settings::default());
    app.accounts = worker;
    app.locations.accounts = Some(loc.clone());

    let _ = update(&mut app, Msg::AskAddAccount(None));
    let _ = update(&mut app, Msg::ConfirmAddAccount);
    wait_for_reply(&mut app);
    assert!(app
        .panel
        .accounts
        .view
        .as_ref()
        .is_some_and(|view| view.pending_add));

    fs::write(
        &loc.login.config_json,
        r#"{"oauthAccount":{"emailAddress":"new@example.test","organizationType":"team"}}"#,
    )
    .expect("new identity");
    fs::write(
        &loc.login.credentials,
        r#"{"claudeAiOauth":{"accessToken":"new-access","refreshToken":"new-refresh","expiresAt":9999999999999}}"#,
    )
    .expect("new credentials");
    let deadline = std::time::Instant::now() + Duration::from_secs(5);
    while std::time::Instant::now() < deadline
        && app
            .panel
            .accounts
            .view
            .as_ref()
            .is_some_and(|v| v.pending_add)
    {
        for (request_id, reply) in app.accounts.poll() {
            let _ = update(&mut app, Msg::AccountsUpdated(request_id, reply));
        }
        std::thread::sleep(Duration::from_millis(5));
    }

    let view = app
        .panel
        .accounts
        .view
        .as_ref()
        .expect("window account view");
    assert!(
        !view.pending_add,
        "the pending add finished without another request"
    );
    assert!(view.rows.iter().any(|row| row.email == "new@example.test"));
    let credentials = fs::read_to_string(&loc.login.credentials).expect("new login remains live");
    assert!(credentials.contains("new-refresh"));
    assert!(!credentials.contains("old-refresh"));
    let _ = fs::remove_dir_all(root);
}

#[test]
fn devops_token_debug_is_redacted_and_closing_settings_clears_the_draft() {
    let token = dawsha_desktop::devops_accounts::SecretToken::new("made-up-secret-token".into());
    let debug = format!("{:?}", Msg::DevopsTokenDraft(token.clone()));
    assert!(!debug.contains("made-up-secret-token"));
    assert!(debug.contains("REDACTED"));

    let mut app = App::new(None, String::new(), Settings::default());
    app.show_settings = true;
    let _ = update(&mut app, Msg::DevopsTokenDraft(token));
    let _ = update(&mut app, Msg::ToggleSettings);
    assert_eq!(
        app.devops_accounts.token,
        dawsha_desktop::devops_accounts::SecretToken::default()
    );
}

#[test]
fn startup_worker_undoes_an_expired_add_after_a_closed_window() {
    let root = scratch();
    let loc = test_locations(&root);
    fs::create_dir_all(loc.login.config_json.parent().expect("config parent"))
        .expect("config folder");
    fs::create_dir_all(loc.login.credentials.parent().expect("credentials parent"))
        .expect("credentials folder");
    let original_config = r#"{"numStartups":7,"oauthAccount":{"emailAddress":"old@example.test","organizationType":"team"}}"#;
    let original_credentials = r#"{"claudeAiOauth":{"accessToken":"old-access","refreshToken":"old-refresh","expiresAt":9999999999999}}"#;
    fs::write(&loc.login.config_json, original_config).expect("old identity");
    fs::write(&loc.login.credentials, original_credentials).expect("old credentials");
    let first_clock: Clock = Arc::new(|| 1_000);
    let mut first_service = test_service(&loc, first_clock);
    first_service.init().expect("initialize old window service");
    first_service
        .begin_add(None)
        .expect("begin the interrupted add");
    drop(first_service);

    let now = 1_000 + dawsha_accounts::service::ADD_TIMEOUT_MS + 1;
    let restart_clock: Clock = Arc::new(move || now);
    let worker = AccountsWorker::spawn(restart_clock, Some(loc.clone()), |locations, clock| {
        test_service(locations, clock)
    });
    let mut app = App::new(None, String::new(), Settings::default());
    app.accounts = worker;
    app.locations.accounts = Some(loc.clone());
    let deadline = std::time::Instant::now() + Duration::from_secs(5);
    while std::time::Instant::now() < deadline && !loc.login.credentials.exists() {
        for (request_id, reply) in app.accounts.poll() {
            let _ = update(&mut app, Msg::AccountsUpdated(request_id, reply));
        }
        std::thread::sleep(Duration::from_millis(5));
    }

    assert_eq!(
        fs::read_to_string(&loc.login.credentials).expect("restored credentials"),
        original_credentials
    );
    let restored: serde_json::Value =
        serde_json::from_str(&fs::read_to_string(&loc.login.config_json).expect("restored config"))
            .expect("config JSON");
    assert_eq!(restored["oauthAccount"]["emailAddress"], "old@example.test");
    assert_eq!(restored["numStartups"], 7);
    let _ = fs::remove_dir_all(root);
}

#[test]
fn saved_rotation_preferences_control_suggestions_and_automatic_switches() {
    let now = dawsha_desktop::services::now_millis();
    let mut active = dawsha_accounts::Account {
        id: "1111111111111111".into(),
        email: "work@example.test".into(),
        organization_name: None,
        organization_id: None,
        plan: None,
        label: "Work".into(),
        color: "blue".into(),
        enabled: true,
        added_at: now - 2,
        last_used_at: None,
        limits: None,
        needs_login: false,
    };
    active.limits = Some(dawsha_accounts::LimitEntry {
        at: now,
        windows: vec![dawsha_accounts::LimitWindow {
            key: "five_hour".into(),
            label: "5-hour".into(),
            percent: 96.0,
            resets_at: Some(now + 3_600_000),
        }],
    });
    let target = dawsha_accounts::Account {
        id: "2222222222222222".into(),
        email: "personal@example.test".into(),
        organization_name: None,
        organization_id: None,
        plan: None,
        label: "Personal".into(),
        color: "teal".into(),
        enabled: true,
        added_at: now - 1,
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
    let make_update = || dawsha_desktop::services::AccountsUpdate {
        view: dawsha_desktop::accounts_view::AccountsView::build(&report, now),
        report: Some(report.clone()),
        message: None,
        claude_limits: report.accounts[0].limits.clone(),
    };
    let mut app = App::new(None, String::new(), Settings::default());
    app.settings.account_settings.near_limit = dawsha_accounts::NearLimit::Off;
    let _ = update(&mut app, Msg::AccountsUpdated(0, Ok(make_update())));
    assert!(app.account_suggestion.is_none());

    app.settings.account_settings.near_limit = dawsha_accounts::NearLimit::Auto;
    app.settings.account_settings.open_tabs = dawsha_accounts::OpenTabs::Leave;
    let _ = update(&mut app, Msg::AccountsUpdated(0, Ok(make_update())));
    assert!(app.accounts.busy(), "automatic rotation queued a switch");

    let mut resume = App::new(None, String::new(), Settings::default());
    let mut pane = dawsha_desktop::pane::Pane::new(
        dawsha_core::snapshot::Snapshot::blank(dawsha_core::ids::SessionId(71), 1, 80, 24),
        dawsha_desktop::pane::Kind::Claude,
    );
    pane.agent_session = Some("conversation-71".into());
    resume.panes.push(pane);
    resume.settings.account_settings.near_limit = dawsha_accounts::NearLimit::Auto;
    resume.settings.account_settings.open_tabs = dawsha_accounts::OpenTabs::Restart;
    let _ = update(&mut resume, Msg::AccountsUpdated(0, Ok(make_update())));
    assert!(resume
        .panel
        .accounts
        .restart_after_switch
        .as_ref()
        .is_some_and(|(_, tabs)| {
            tabs.iter()
                .any(|tab| tab.conversation.as_deref() == Some("conversation-71"))
        }));
}

#[test]
fn top_bar_account_entry_opens_the_accounts_panel() {
    let mut app = App::new(None, String::new(), Settings::default());
    app.settings.account_settings.show_in_topbar = true;
    let _bar = dawsha_desktop::view::view(&app, iced::window::Id::unique());
    drop(_bar);
    let _ = update(&mut app, Msg::OpenAccountSwitcher);
    assert!(app.panel.open);
    assert_eq!(app.panel.tab, PanelTab::Accounts);
}

#[test]
fn open_tabs_ask_offers_switch_only_or_resume_and_correlates_the_reply() {
    use dawsha_desktop::panel::Confirm;
    use dawsha_desktop::services::AccountOp;

    let mut app = App::new(None, String::new(), Settings::default());
    let mut pane = dawsha_desktop::pane::Pane::new(
        dawsha_core::snapshot::Snapshot::blank(dawsha_core::ids::SessionId(51), 1, 80, 24),
        dawsha_desktop::pane::Kind::Claude,
    );
    pane.agent_session = Some("conversation-51".into());
    app.panes.push(pane);
    app.settings.account_settings.open_tabs = dawsha_accounts::OpenTabs::Ask;
    let _ = update(
        &mut app,
        Msg::AskAccount(Confirm {
            op: AccountOp::Switch("account-2".into()),
            label: "Personal".into(),
        }),
    );
    assert_eq!(
        app.panel.accounts.tabs_choice.as_ref().map(Vec::len),
        Some(1)
    );
    let dialog = dawsha_desktop::view::view(&app, iced::window::Id::unique());
    drop(dialog);

    let _ = update(&mut app, Msg::ConfirmAccountTabs(true));
    let request_id = app
        .panel
        .accounts
        .restart_after_switch
        .as_ref()
        .map(|(id, _)| *id)
        .expect("resume choice is attached to the switch request");
    let _ = update(
        &mut app,
        Msg::AccountsUpdated(request_id.saturating_add(1), Err("late read".into())),
    );
    assert_eq!(
        app.panel
            .accounts
            .restart_after_switch
            .as_ref()
            .map(|(id, _)| *id),
        Some(request_id),
        "a reply from another request cannot consume the resume choice"
    );
}

#[test]
fn a_successful_account_switch_resumes_matched_and_unmatched_claude_panes() {
    use dawsha_core::message::Message;
    use dawsha_desktop::panel::ClaudeResumeTab;

    let root = scratch();
    let mut app = App::new(None, String::new(), Settings::default());
    let session = dawsha_core::ids::SessionId(61);
    let mut pane = dawsha_desktop::pane::Pane::new(
        dawsha_core::snapshot::Snapshot::blank(session, 1, 80, 24),
        dawsha_desktop::pane::Kind::Claude,
    );
    pane.agent_session = Some("conversation-61".into());
    pane.launch = Some(dawsha_supervisor::pane_env::Launch {
        pid: 610,
        started_at: 1,
        cwd: root.to_string_lossy().into_owned(),
    });
    app.panes.push(pane);
    let untracked_session = dawsha_core::ids::SessionId(62);
    let mut untracked = dawsha_desktop::pane::Pane::new(
        dawsha_core::snapshot::Snapshot::blank(untracked_session, 1, 80, 24),
        dawsha_desktop::pane::Kind::Claude,
    );
    untracked.launch = Some(dawsha_supervisor::pane_env::Launch {
        pid: 620,
        started_at: 2,
        cwd: root.to_string_lossy().into_owned(),
    });
    app.panes.push(untracked);
    app.panel.accounts.restart_after_switch = Some((
        88,
        vec![
            ClaudeResumeTab {
                session,
                conversation: Some("conversation-61".into()),
                cwd: root.to_string_lossy().into_owned(),
            },
            ClaudeResumeTab {
                session: untracked_session,
                conversation: None,
                cwd: root.to_string_lossy().into_owned(),
            },
        ],
    ));

    let _ = update(
        &mut app,
        Msg::AccountsUpdated(
            88,
            Ok(dawsha_desktop::services::AccountsUpdate {
                report: None,
                view: dawsha_desktop::accounts_view::AccountsView::default(),
                message: None,
                claude_limits: None,
            }),
        ),
    );
    assert!(app.unsent.iter().any(|message| {
        matches!(message, Message::Kill { session: killed } if *killed == session)
    }));
    assert!(app.unsent.iter().any(|message| {
        matches!(message, Message::Kill { session: killed } if *killed == untracked_session)
    }));
    assert!(app.unsent.iter().any(|message| {
        matches!(message, Message::Spawn { args, cwd, .. }
            if args.iter().any(|arg| arg == "conversation-61") && cwd == &root.to_string_lossy())
    }));
    assert!(app.unsent.iter().any(|message| {
        matches!(message, Message::Spawn { args, .. }
            if args.iter().any(|arg| arg == "--continue"))
    }));
    let _ = fs::remove_dir_all(root);
}
