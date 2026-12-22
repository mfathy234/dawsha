//! Switching by itself, restarting tabs after a switch and limit warnings, with made-up accounts.

use dawsha_accounts::{Account, AccountsReport, LimitEntry, LimitWindow, NearLimit, OpenTabs};
use dawsha_core::ids::SessionId;
use dawsha_core::message::Message;
use dawsha_core::snapshot::Snapshot;
use dawsha_desktop::account_resume::{restore_resume_flags, RestoreTab};
use dawsha_desktop::accounts_view::AccountsView;
use dawsha_desktop::app::{apply, update, App, Msg};
use dawsha_desktop::pane::{Kind, Pane};
use dawsha_desktop::panel::Confirm;
use dawsha_desktop::services::{now_millis, AccountOp, AccountsUpdate};
use dawsha_desktop::settings::Settings;
use dawsha_supervisor::pane_env::Launch;
use std::time::{Duration, Instant};

const WORK: &str = "1111111111111111";
const HOME: &str = "2222222222222222";
const FOLDER: &str = r"C:\made up\مشروع";

fn limits(percent: f64) -> LimitEntry {
    LimitEntry {
        at: now_millis(),
        windows: vec![LimitWindow {
            key: "five_hour".into(),
            label: "5-hour".into(),
            percent,
            resets_at: Some(4_000_000_000_000),
        }],
    }
}

fn account(id: &str, label: &str, percent: f64) -> Account {
    Account {
        id: id.into(),
        email: format!("{id}@example.test"),
        organization_name: None,
        organization_id: None,
        plan: None,
        label: label.into(),
        color: "blue".into(),
        enabled: true,
        added_at: 1,
        last_used_at: None,
        limits: Some(limits(percent)),
        needs_login: false,
    }
}

fn reading(active: &str, message: Option<&str>) -> AccountsUpdate {
    let report = AccountsReport {
        available: true,
        reason: None,
        accounts: vec![account(WORK, "Work", 96.0), account(HOME, "Personal", 10.0)],
        active_id: Some(active.into()),
        live: None,
        active_since: 0,
        pending_add: None,
    };
    AccountsUpdate {
        view: AccountsView::build(&report, now_millis()),
        claude_limits: report
            .accounts
            .iter()
            .find(|account| account.id == active)
            .and_then(|account| account.limits.clone()),
        report: Some(report),
        message: message.map(str::to_string),
    }
}

fn app(near: NearLimit, tabs: OpenTabs) -> App {
    let mut app = App::new(None, String::new(), Settings::default());
    app.settings.account_settings.near_limit = near;
    app.settings.account_settings.open_tabs = tabs;
    app
}

fn feed(app: &mut App, id: u64, result: Result<AccountsUpdate, String>) {
    app.panel.accounts.busy = false;
    let _ = update(app, Msg::AccountsUpdated(id, result));
}

#[test]
fn an_automatic_switch_is_tried_once_and_then_suggested() {
    let mut app = app(NearLimit::Auto, OpenTabs::Leave);
    feed(&mut app, 0, Ok(reading(WORK, None)));
    let switch = app.panel.accounts.switching.clone().expect("a switch");
    assert_eq!(switch.name, "Personal");
    assert!(app.account_suggestion.is_none());

    feed(&mut app, switch.request_id, Err("It failed.".into()));
    assert_eq!(
        app.account_suggestion.as_ref().map(|d| d.to_id.as_str()),
        Some(HOME)
    );
    feed(&mut app, 0, Ok(reading(WORK, None)));
    assert!(app.panel.accounts.switching.is_none(), "not tried again");
}

#[test]
fn an_automatic_switch_says_so_and_offers_undo() {
    let mut app = app(NearLimit::Auto, OpenTabs::Leave);
    feed(&mut app, 0, Ok(reading(WORK, None)));
    let id = app
        .panel
        .accounts
        .switching
        .as_ref()
        .expect("a switch")
        .request_id;
    feed(
        &mut app,
        id,
        Ok(reading(HOME, Some("Switched to Personal."))),
    );
    let notice = app.panel.accounts.notice.clone().expect("a notice");
    assert!(notice.text.starts_with("Work is at 96%"), "{}", notice.text);
    assert!(notice.text.contains("Personal has the most room"));
    assert!(notice.text.ends_with("Dawsha switched to it."));
    assert_eq!(notice.undo, Some((WORK.to_string(), false)));
}

#[test]
fn nothing_happens_while_an_account_is_being_added() {
    let mut app = app(NearLimit::Auto, OpenTabs::Leave);
    let mut pending = reading(WORK, None);
    if let Some(report) = pending.report.as_mut() {
        report.pending_add = Some(dawsha_accounts::vault::PendingAdd {
            started_at: 1,
            replace_id: None,
            previous_id: None,
        });
    }
    feed(&mut app, 0, Ok(pending));
    assert!(app.panel.accounts.switching.is_none());
    assert!(app.account_suggestion.is_none());
}

#[test]
fn the_accounts_are_checked_with_the_panel_closed_without_holding_the_person_back() {
    let mut app = app(NearLimit::Suggest, OpenTabs::Ask);
    assert!(!app.panel.open);
    let _ = update(&mut app, Msg::Tick);
    let first = app.panel.accounts.watch_id.expect("a background read");
    assert!(!app.panel.accounts.busy && !app.accounts.busy());
    let _ = update(&mut app, Msg::Tick);
    assert_eq!(app.panel.accounts.watch_id, Some(first), "one at a time");
    let now = Instant::now();
    app.panel.accounts.watch_id = None;
    assert!(!app.panel.watch_due(now, Duration::from_secs(10)));
    assert!(app
        .panel
        .watch_due(now + Duration::from_secs(10), Duration::from_secs(10)));
}

#[test]
fn one_unknown_tab_continues_per_folder_and_none_beside_a_known_one() {
    let tab = |session_id: Option<&str>, folder: &str| RestoreTab {
        session_id: session_id.map(str::to_string),
        folder: folder.into(),
    };
    let flags = restore_resume_flags(&[
        tab(None, r"C:\a"),
        tab(None, "c:/A/"),
        tab(None, r"C:\b"),
        tab(Some("x"), r"C:\b"),
        tab(None, "/srv/A"),
        tab(None, "/srv/a"),
    ]);
    assert_eq!(flags, [true, false, false, true, true, true]);
}

fn claude(app: &mut App, session: u64, conversation: Option<&str>) {
    let id = SessionId(session);
    let mut pane = Pane::new(Snapshot::blank(id, 1, 80, 24), Kind::Claude);
    pane.agent_session = conversation.map(str::to_string);
    pane.launch = Some(Launch {
        pid: 1,
        started_at: session,
        cwd: FOLDER.into(),
    });
    app.panes.push(pane);
    dawsha_desktop::pane::name_panes(&mut app.panes);
}

fn switch_and_resume(app: &mut App) {
    let _ = update(
        app,
        Msg::AskAccount(Confirm {
            op: AccountOp::Switch(HOME.into()),
            label: "Personal".into(),
        }),
    );
    let _ = update(app, Msg::ConfirmAccountTabs(true));
    let id = app
        .panel
        .accounts
        .switching
        .as_ref()
        .expect("switch")
        .request_id;
    app.unsent.clear();
    feed(app, id, Ok(reading(HOME, Some("Switched to Personal."))));
}

fn spawned(app: &App) -> Vec<Vec<String>> {
    app.unsent
        .iter()
        .filter_map(|message| match message {
            Message::Spawn { args, .. } => Some(args.clone()),
            _ => None,
        })
        .collect()
}

/// What the supervisor sends for the session it started for the `index`th restart.
fn arrive(app: &mut App, session: u64, index: usize) {
    let command = app.panel.accounts.resuming[index].command.clone();
    let session = SessionId(session);
    apply(app, Message::Info { session, command });
    apply(
        app,
        Message::Started {
            session,
            pid: 2,
            started_at: 99,
            cwd: FOLDER.into(),
        },
    );
    apply(app, Message::Snapshot(Snapshot::blank(session, 1, 80, 24)));
}

#[test]
fn restarted_tabs_keep_their_place_name_and_focus() {
    let mut app = app(NearLimit::Off, OpenTabs::Ask);
    claude(&mut app, 1, None);
    claude(&mut app, 2, Some("before"));
    claude(&mut app, 3, None);
    app.focused = 1;
    let _ = update(
        &mut app,
        Msg::AskAccount(Confirm {
            op: AccountOp::Switch(HOME.into()),
            label: "Personal".into(),
        }),
    );
    // The conversation moved on while the question was open.
    app.panes[1].agent_session = Some("after".into());
    let _ = update(&mut app, Msg::CancelAccount);
    switch_and_resume(&mut app);

    let args = spawned(&app);
    assert_eq!(args.len(), 3);
    assert!(args.iter().any(|a| a.contains(&"after".to_string())));
    assert!(!args.iter().any(|a| a.contains(&"--continue".to_string())));
    let names: Vec<String> = app.panes.iter().map(|p| p.name.clone()).collect();

    arrive(&mut app, 10, 1);
    let ids: Vec<u64> = app.panes.iter().map(|p| p.snapshot.session.0).collect();
    assert_eq!(ids, [1, 10, 3]);
    assert_eq!(app.focused, 1);
    assert_eq!(
        app.panes.iter().map(|p| p.name.clone()).collect::<Vec<_>>(),
        names
    );
    assert_eq!(app.panes[1].agent_session.as_deref(), Some("after"));
}

#[test]
fn unknown_tabs_in_one_folder_continue_once() {
    let mut app = app(NearLimit::Off, OpenTabs::Ask);
    claude(&mut app, 1, None);
    claude(&mut app, 2, None);
    switch_and_resume(&mut app);
    let continued = spawned(&app)
        .iter()
        .filter(|a| a.contains(&"--continue".to_string()))
        .count();
    assert_eq!((spawned(&app).len(), continued), (2, 1));
}

#[test]
fn a_tab_that_does_not_start_is_kept_to_try_again() {
    let mut app = app(NearLimit::Off, OpenTabs::Ask);
    claude(&mut app, 1, Some("keep-me"));
    switch_and_resume(&mut app);
    apply(
        &mut app,
        Message::Notice {
            text: "Could not start cmd.exe. Check that it is installed.".into(),
        },
    );
    assert_eq!(app.panes.len(), 1, "the old pane stays");
    let failed = app.panel.accounts.resume_failed[0].clone();
    assert_eq!(failed.conversation.as_deref(), Some("keep-me"));
    assert_eq!(failed.cwd, FOLDER);
    let _view = dawsha_desktop::view::view(&app, iced::window::Id::unique());
    drop(_view);

    app.unsent.clear();
    let _ = update(&mut app, Msg::RetryAccountResume);
    assert!(spawned(&app)[0].contains(&"keep-me".to_string()));
    app.panel.accounts.resuming[0].since = Instant::now() - Duration::from_secs(60);
    let _ = update(&mut app, Msg::Tick);
    assert_eq!(app.panel.accounts.resume_failed.len(), 1);
}

#[test]
fn a_manual_switch_can_be_undone() {
    let mut app = app(NearLimit::Off, OpenTabs::Ask);
    feed(&mut app, 0, Ok(reading(WORK, None)));
    claude(&mut app, 1, Some("talk"));
    switch_and_resume(&mut app);
    let notice = app.panel.accounts.notice.clone().expect("a notice");
    assert_eq!(
        notice.text,
        "Switched to Personal. The Claude tab was resumed."
    );
    assert_eq!(notice.undo, Some((WORK.to_string(), true)));
    let _view = dawsha_desktop::view::view(&app, iced::window::Id::unique());
    drop(_view);
    app.panel.accounts.busy = false;
    let _ = update(&mut app, Msg::UndoAccountSwitch);
    let back = app
        .panel
        .accounts
        .switching
        .clone()
        .expect("switching back");
    assert_eq!((back.name.as_str(), back.restart), ("Work", true));
}

#[test]
fn a_warning_is_recorded_at_once_and_saved_beside_other_settings() {
    let root = std::env::temp_dir().join(format!("dawsha-warned-{}", std::process::id()));
    let file = root.join("settings.json");
    let mut app = app(NearLimit::Off, OpenTabs::Ask);
    app.settings_file = Some(file.clone());
    feed(&mut app, 0, Ok(reading(WORK, None)));
    assert!(app
        .settings
        .warned_usage_windows
        .contains_key("claude:five_hour"));
    let _ = update(&mut app, Msg::SetNotificationSound(true));
    let saved =
        dawsha_desktop::settings::parse(&std::fs::read_to_string(&file).expect("saved settings")).0;
    assert!(saved.notification_sound);
    assert!(saved.warned_usage_windows.contains_key("claude:five_hour"));
    assert_eq!(std::fs::read_dir(&root).expect("folder").count(), 1);
    let _ = std::fs::remove_dir_all(root);
}
