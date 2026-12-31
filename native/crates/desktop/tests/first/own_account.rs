//! Claude sessions on an account of their own: starting, moving, switching beside them, and removing the account.

use dawsha_accounts::{Account, AccountsReport, LoginPaths};
use dawsha_core::ids::SessionId;
use dawsha_core::message::Message;
use dawsha_core::snapshot::Snapshot;
use dawsha_desktop::accounts_view::AccountsView;
use dawsha_desktop::app::own_account::{Move, OwnMsg};
use dawsha_desktop::app::pane_menu::{rows, PaneMenuMsg, Row, Sub};
use dawsha_desktop::app::sidebar::Menu;
use dawsha_desktop::app::{apply, update, App, Msg};
use dawsha_desktop::pane::{Kind, Pane};
use dawsha_desktop::panel::Confirm;
use dawsha_desktop::services::{now_millis, AccountOp, AccountsLocations};
use dawsha_desktop::settings::{parse, to_json, Settings};
use dawsha_desktop::worktree_setup::Account as On;
use dawsha_supervisor::pane_env::Launch;
use iced::keyboard::{key::Named, Event, Key, Location, Modifiers};
use std::path::PathBuf;

const WORK: &str = "1111111111111111";
const HOME: &str = "2222222222222222";

struct Place(PathBuf);

impl Place {
    fn home(&self, id: &str) -> String {
        let home = self.0.join("data").join("accounts").join("homes").join(id);
        home.to_string_lossy().into_owned()
    }
}

impl Drop for Place {
    fn drop(&mut self) {
        // The links go first, as the app does it.
        for id in [WORK, HOME] {
            let _ = dawsha_accounts::homes::remove(self.home(id).as_ref());
        }
        let _ = std::fs::remove_dir_all(&self.0);
    }
}

fn account(id: &str, label: &str) -> Account {
    Account {
        id: id.into(),
        email: format!("{label}@example.test"),
        organization_name: None,
        organization_id: None,
        plan: None,
        label: label.into(),
        color: "blue".into(),
        enabled: true,
        added_at: 1,
        last_used_at: None,
        limits: None,
        needs_login: false,
    }
}

/// Two saved accounts, Work in use, and a made-up Claude folder.
fn app(name: &str) -> (App, Place) {
    let root = std::env::temp_dir().join(format!("dawsha-own-{name}-{}", std::process::id()));
    std::fs::create_dir_all(root.join(".claude")).expect("folder");
    let mut app = App::new(None, String::new(), Settings::default());
    app.locations.accounts = Some(AccountsLocations {
        login: LoginPaths {
            config_json: root.join(".claude.json"),
            credentials: root.join(".claude").join(".credentials.json"),
        },
        user_data: root.join("data"),
        api_base: None,
        codex_auth: None,
        agy_accounts: None,
    });
    let report = AccountsReport {
        available: true,
        reason: None,
        accounts: vec![account(WORK, "Work"), account(HOME, "Personal")],
        active_id: Some(WORK.into()),
        live: None,
        active_since: 0,
        pending_add: None,
    };
    app.panel.accounts.view = Some(AccountsView::build(&report, now_millis()));
    app.own.can = true;
    (app, Place(root))
}

fn claude(app: &mut App, session: u64, conversation: Option<&str>, account: Option<&str>) {
    let mut pane = Pane::new(Snapshot::blank(SessionId(session), 1, 80, 24), Kind::Claude);
    pane.agent_session = conversation.map(str::to_string);
    pane.account = account.map(str::to_string);
    pane.launch = Some(Launch {
        pid: 1,
        started_at: session,
        cwd: "C:/made up".into(),
    });
    app.panes.push(pane);
}

fn ask(app: &mut App, session: u64, to: Option<&str>) {
    let session = SessionId(session);
    let to = to.map(str::to_string);
    let _ = update(app, Msg::Own(OwnMsg::Ask(Move { session, to })));
}

/// The folder and arguments of each session asked for on an account of its own.
fn own_starts(app: &App) -> Vec<(String, Vec<String>)> {
    app.unsent
        .iter()
        .filter_map(|message| match message {
            Message::SpawnAs {
                claude_home, args, ..
            } => Some((claude_home.clone(), args.clone())),
            _ => None,
        })
        .collect()
}

/// What the supervisor sends for the session it started for a restart.
fn arrive(app: &mut App, session: u64, at: usize, folder: Option<String>) {
    let pending = app.panel.accounts.resuming[at].clone();
    let session = SessionId(session);
    if let Some(folder) = folder {
        apply(app, Message::ClaudeHome { session, folder });
    }
    let command = pending.command;
    apply(app, Message::Info { session, command });
    apply(
        app,
        Message::Started {
            session,
            pid: 2,
            started_at: 99,
            cwd: pending.cwd,
        },
    );
    apply(app, Message::Snapshot(Snapshot::blank(session, 1, 80, 24)));
}

#[test]
fn a_session_moves_in_a_copy_after_a_yes_and_keeps_its_place() {
    let (mut app, place) = app("move");
    claude(&mut app, 1, Some("talk"), None);
    claude(&mut app, 2, None, None);
    ask(&mut app, 1, Some(HOME));
    assert!(own_starts(&app).is_empty(), "nothing moves before the yes");
    let shown = dawsha_desktop::view::view(&app, iced::window::Id::unique());
    drop(shown);

    let _ = update(&mut app, Msg::Own(OwnMsg::Confirm));
    let starts = own_starts(&app);
    assert_eq!(starts.len(), 1);
    assert_eq!(starts[0].0, place.home(HOME));
    // Dawsha has no login for it, so Claude is told to ask, before any flag.
    assert_eq!(starts[0].1[..3], ["/login", "-r", "talk"]);
    let killed = |m: &Message| matches!(m, Message::Kill { session } if session.0 == 1);
    assert!(app.unsent.iter().any(killed));

    let folder = place.home(HOME);
    arrive(&mut app, 10, 0, Some(folder));
    let ids: Vec<u64> = app.panes.iter().map(|p| p.snapshot.session.0).collect();
    assert_eq!(ids, [10, 2]);
    assert_eq!(app.panes[0].account.as_deref(), Some(HOME));
    // The conversation stays Work's until Claude has made the copy.
    assert_eq!(app.panes[0].agent_session, None);
    let found = |id: &str| Msg::PaneSessions(vec![(SessionId(10), id.to_string())]);
    let _ = update(&mut app, found("talk"));
    assert_eq!(app.panes[0].agent_session, None);
    assert_eq!(app.settings.account_of("talk"), None);
    let _ = update(&mut app, found("copy"));
    assert_eq!(app.panes[0].agent_session.as_deref(), Some("copy"));
    assert_eq!(app.settings.account_of("copy"), Some(HOME));
    let (read, warnings) = parse(&to_json(&app.settings));
    assert!(warnings.is_empty(), "{warnings:?}");
    assert_eq!(read.account_of("copy"), Some(HOME));
}

/// Keeps a made-up login for an account, as Dawsha does when it is added.
#[cfg(windows)]
fn save_login(place: &Place, account: Account) {
    use dawsha_accounts::{AccountVault, SavedLogin};
    let oauth = serde_json::json!({"emailAddress": account.email, "accountUuid": "made-up"});
    let login = serde_json::json!({"claudeAiOauth": {
        "accessToken": "a", "refreshToken": "r", "expiresAt": 9_999_999_999_999_i64, "accountUuid": "made-up"
    }});
    let login = SavedLogin {
        credentials: login.to_string(),
        oauth_account: oauth.as_object().expect("object").clone(),
    };
    let data = place.0.join("data");
    let keystore = dawsha_desktop::services::Keystore::open(&data);
    let mut vault = AccountVault::new(&data.join("accounts"), keystore);
    vault.save(account, &login).expect("save");
}

#[cfg(windows)]
#[test]
fn a_session_moves_to_a_saved_account_without_a_second_sign_in() {
    let (mut app, place) = app("saved");
    save_login(&place, account(HOME, "Personal"));
    claude(&mut app, 1, Some("talk"), None);
    ask(&mut app, 1, Some(HOME));
    let _ = update(&mut app, Msg::Own(OwnMsg::Confirm));
    let starts = own_starts(&app);
    assert_eq!(starts[0].0, place.home(HOME));
    assert_eq!(starts[0].1[..2], ["-r", "talk"], "no /login");
    let who = dawsha_accounts::homes::signed_in(starts[0].0.as_ref(), now_millis());
    assert_eq!(who.expect("signed in").email, "Personal@example.test");
}

/// What a press on the account's name in session 1's header sends.
fn press_name(app: &mut App) {
    let list = PaneMenuMsg::List(Sub::Account, 1, 900.0, 100.0);
    let _ = update(app, Msg::PaneMenu(list));
}

fn press_key(app: &mut App, named: Named) {
    let key = Key::Named(named);
    let event = Event::KeyPressed {
        key: key.clone(),
        modified_key: key,
        physical_key: iced::keyboard::key::Physical::Unidentified(
            iced::keyboard::key::NativeCode::Unidentified,
        ),
        location: Location::Standard,
        modifiers: Modifiers::empty(),
        text: None,
        repeat: false,
    };
    let _ = update(app, Msg::Key(event));
}

#[test]
fn the_account_name_opens_the_list_that_moves_the_session() {
    let (mut app, _place) = app("name");
    claude(&mut app, 1, Some("talk"), None);
    app.own.logins.insert(WORK.into(), None);
    app.own.logins.insert(HOME.into(), None);
    // Only an account whose saved login stopped working asks for a sign-in.
    let view = app.panel.accounts.view.as_mut().expect("accounts");
    view.rows[1].needs_login = true;
    press_name(&mut app);
    let shown: Vec<(String, bool, Option<String>)> = rows(&app, 0, Vec::new())
        .into_iter()
        .filter_map(|row| match row {
            Row::Item(item) => Some((item.label, item.checked, item.hint)),
            _ => None,
        })
        .collect();
    let main = ("Work".to_string(), true, None);
    let work = ("Work".to_string(), false, None);
    let home = ("Personal".to_string(), false, Some("sign in once".into()));
    assert_eq!(shown, [main, work, home]);
    drop(dawsha_desktop::view::view(&app, iced::window::Id::unique()));

    // Escape closes the list; it does not lead to the "…" menu, which was never open.
    press_key(&mut app, Named::Escape);
    assert!(app.sidebar.menu.is_none());
    press_name(&mut app);
    press_name(&mut app);
    assert!(app.sidebar.menu.is_none(), "a second press closes it");

    press_name(&mut app);
    press_key(&mut app, Named::ArrowDown);
    press_key(&mut app, Named::Enter);
    assert!(app.sidebar.menu.is_none());
    let asked = app.own.moving.as_ref().expect("the question");
    assert_eq!(asked.to.as_deref(), Some(HOME));
}

#[test]
fn the_list_says_why_a_working_session_cannot_move() {
    let (mut app, _place) = app("name-busy");
    claude(&mut app, 1, None, None);
    app.panes[0].activity = Some(dawsha_status::rules::RuleState::Working);
    press_name(&mut app);
    let rows = rows(&app, 0, Vec::new());
    assert!(matches!(
        rows[0],
        Row::Refused("Wait until this session has finished")
    ));
    let pressable = |row: &Row| matches!(row, Row::Item(item) if item.press.is_some());
    assert!(!rows.iter().any(pressable));
}

const CLAUDE: usize = 1;
const CODEX: usize = 2;

/// How many sessions were asked for on the main account.
fn main_starts(app: &App) -> usize {
    let plain = |message: &&Message| matches!(message, Message::Spawn { .. });
    app.unsent.iter().filter(plain).count()
}

fn asking(app: &App) -> bool {
    matches!(app.sidebar.menu, Some(Menu::Start(CLAUDE, _)))
}

#[test]
fn a_new_session_starts_on_the_main_account_unless_told_to_ask() {
    let (mut app, _place) = app("start-main");
    let _ = update(&mut app, Msg::Start(CLAUDE));
    assert!(app.sidebar.menu.is_none());
    assert_eq!(main_starts(&app), 1);
}

#[test]
fn a_new_session_asks_for_its_account_first() {
    let (mut app, place) = app("start-ask");
    app.settings.account_settings.ask_on_start = true;
    app.show_new = true;
    let _ = update(&mut app, Msg::Start(CLAUDE));
    assert!(asking(&app) && !app.show_new);
    drop(dawsha_desktop::view::view(&app, iced::window::Id::unique()));
    press_key(&mut app, Named::Escape);
    assert!(app.sidebar.menu.is_none());
    assert!(app.unsent.is_empty(), "nothing starts without an answer");

    // The main account stands first, so Enter alone starts as before.
    let _ = update(&mut app, Msg::Start(CLAUDE));
    press_key(&mut app, Named::Enter);
    assert!(app.sidebar.menu.is_none());
    assert_eq!(main_starts(&app), 1);
    assert!(own_starts(&app).is_empty());

    let _ = update(&mut app, Msg::Start(CLAUDE));
    press_key(&mut app, Named::End);
    press_key(&mut app, Named::Enter);
    let starts = own_starts(&app);
    assert_eq!(starts.len(), 1);
    assert_eq!(starts[0].0, place.home(HOME));
    assert_eq!(main_starts(&app), 1);
}

#[test]
fn only_a_start_with_a_choice_of_account_asks() {
    let (mut app, _place) = app("start-when");
    app.settings.account_settings.ask_on_start = true;
    let _ = update(&mut app, Msg::Start(CODEX));
    assert!(app.sidebar.menu.is_none(), "Codex has one account");

    // An older background service can only use the main one.
    app.own.can = false;
    let _ = update(&mut app, Msg::Start(CLAUDE));
    assert!(app.sidebar.menu.is_none());
    app.own.can = true;

    // Not read yet is not the same as only one.
    let read = app.panel.accounts.view.take();
    let _ = update(&mut app, Msg::Start(CLAUDE));
    assert!(asking(&app));
    app.sidebar.menu = None;
    app.panel.accounts.view = read;
    let view = app.panel.accounts.view.as_mut().expect("accounts");
    view.rows.retain(|row| row.active);
    let _ = update(&mut app, Msg::Start(CLAUDE));
    assert!(app.sidebar.menu.is_none(), "one account needs no question");
}

#[test]
fn a_start_that_waits_for_its_account_does_not_move_to_another_folder() {
    let (mut app, place) = app("start-folder");
    app.settings.account_settings.ask_on_start = true;
    let _ = update(&mut app, Msg::Start(CLAUDE));
    assert!(asking(&app));
    let folder = place.0.to_string_lossy().into_owned();
    let _ = update(&mut app, Msg::UseFolder(folder));
    assert!(app.sidebar.menu.is_none());
    assert!(app.unsent.is_empty());
}

#[test]
fn a_new_worktree_keeps_the_account_picked_for_it() {
    let (mut app, place) = app("start-worktree");
    let folder = place.0.to_string_lossy().into_owned();
    let made = dawsha_workspace::SessionWorktree {
        path: folder.clone(),
        branch: "made-up".into(),
        warning: None,
    };
    let on = On::Own(HOME.into());
    let _ = update(&mut app, Msg::WorktreeMade(CLAUDE, on, folder, Ok(made)));
    assert_eq!(own_starts(&app)[0].0, place.home(HOME));
}

#[test]
fn an_account_has_one_face_in_the_bar_and_in_the_lists() {
    let (mut app, _place) = app("face");
    claude(&mut app, 1, None, None);
    press_name(&mut app);
    let faces: Vec<String> = rows(&app, 0, Vec::new())
        .into_iter()
        .filter_map(|row| match row {
            Row::Item(item) => item.face.map(|face| face.initials),
            _ => None,
        })
        .collect();
    assert_eq!(faces, ["W", "W", "P"]);

    // The keyboard goes on from the row under the pointer, so only one is lit.
    let _ = update(&mut app, Msg::PaneMenu(PaneMenuMsg::Point(2)));
    assert_eq!(app.pane_menu.cursor, 2);
    assert!(app.sidebar.menu.is_some());

    // Without a label the name is the email, but its end says nothing about who it is.
    let view = app.panel.accounts.view.as_mut().expect("accounts");
    view.rows[1].label.clear();
    view.rows[1].email = "sam.lee@example.test".into();
    assert_eq!(view.rows[1].face().initials, "SL");
}

#[test]
fn asking_for_the_account_is_saved() {
    let mut settings = Settings::default();
    assert!(!settings.account_settings.ask_on_start);
    settings.account_settings.ask_on_start = true;
    let (read, _) = parse(&to_json(&settings));
    assert!(read.account_settings.ask_on_start);
}

#[test]
fn a_working_session_does_not_move() {
    let (mut app, _place) = app("busy");
    claude(&mut app, 1, None, None);
    app.panes[0].activity = Some(dawsha_status::rules::RuleState::Working);
    ask(&mut app, 1, Some(HOME));
    assert!(app.unsent.is_empty());
    assert_eq!(app.status, "Wait until this session has finished.");
}

#[test]
fn an_older_background_service_is_never_sent_an_account() {
    let (mut app, place) = app("old");
    app.own.can = false;
    claude(&mut app, 1, None, None);
    ask(&mut app, 1, Some(HOME));
    assert!(app.unsent.is_empty());
    assert!(app.status.starts_with("Restart the background service"));
    assert!(!std::path::Path::new(&place.home(HOME)).exists());
}

#[test]
fn a_switch_leaves_a_session_on_its_own_account_alone() {
    let (mut app, _place) = app("switch");
    claude(&mut app, 1, Some("main"), None);
    claude(&mut app, 2, Some("own"), Some(HOME));
    let confirm = Confirm {
        op: AccountOp::Switch(HOME.into()),
        label: "Personal".into(),
    };
    app.settings.account_settings.open_tabs = dawsha_accounts::OpenTabs::Ask;
    let _ = update(&mut app, Msg::AskAccount(confirm));
    let tabs = app.panel.accounts.tabs_choice.as_ref().expect("tabs");
    let asked: Vec<u64> = tabs.iter().map(|tab| tab.session.0).collect();
    assert_eq!(asked, [1]);
}

#[test]
fn an_account_in_use_is_not_removed() {
    let (mut app, _place) = app("remove");
    claude(&mut app, 1, None, Some(HOME));
    let confirm = Confirm {
        op: AccountOp::Remove(HOME.into()),
        label: "Personal".into(),
    };
    let _ = update(&mut app, Msg::AskAccount(confirm.clone()));
    assert!(app.panel.accounts.confirm.is_none());
    let why = app.panel.accounts.error.clone().expect("a reason");
    assert_eq!(why, "Close the session that is open on Personal first.");

    app.panes[0].exit = Some(Some(0));
    let _ = update(&mut app, Msg::AskAccount(confirm));
    assert!(app.panel.accounts.confirm.is_some());
}

#[test]
fn the_account_of_a_running_session_comes_from_the_background_service() {
    let (mut app, place) = app("told");
    claude(&mut app, 1, None, None);
    let session = SessionId(1);
    let elsewhere = String::from("C:/somewhere/else");
    let told = |folder| Message::ClaudeHome { session, folder };
    apply(&mut app, told(elsewhere));
    assert_eq!(app.panes[0].account, None);
    apply(&mut app, told(place.home(HOME)));
    assert_eq!(app.panes[0].account.as_deref(), Some(HOME));
}
