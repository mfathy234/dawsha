//! Claude sessions on an account of their own: which account a start uses, who each account's folder is signed in as, and
//! moving a session to another account. The supervisor says which folder each session runs with, so nothing here is guessed.

use super::pane_menu::{PaneMenu, Sub};
use super::sidebar::Menu;
use super::{account_resume, change_settings, position, App, Msg};
use crate::accounts_view::AccountRow;
use crate::pane::{Kind, Pane};
use crate::panel::FailedResume;
use crate::services::now_millis;
use crate::worktree_setup::Account;
use dawsha_accounts::homes;
use dawsha_core::ids::SessionId;
use dawsha_core::message::Message;
use dawsha_status::rules::RuleState;
use iced::Task;
use std::collections::HashMap;
use std::path::{Path, PathBuf};
use std::time::{Duration, Instant};

/// How often the sign-ins are read while someone may be signing in, and otherwise.
const SOON: Duration = Duration::from_secs(3);
const LATER: Duration = Duration::from_secs(30);
/// How many conversations keep their account.
const REMEMBERED: usize = 2000;
pub const OLD_SERVICE: &str = "Restart the background service to use this";

#[derive(Debug, Default)]
pub struct State {
    /// The supervisor can start a session on its own account.
    pub can: bool,
    /// The accounts of sessions whose first screen has not arrived yet.
    pub(super) coming: HashMap<SessionId, String>,
    /// The email each account's own folder is signed in with; None when it is signed out.
    pub logins: HashMap<String, Option<String>>,
    looked_at: Option<Instant>,
    looking: bool,
    /// The move that waits for a yes.
    pub moving: Option<Move>,
}

/// A session to move, and the account it goes to; None is the main one.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Move {
    pub session: SessionId,
    pub to: Option<String>,
}

#[derive(Debug, Clone)]
pub enum OwnMsg {
    Looked(HashMap<String, Option<String>>),
    /// Moves a session, asking first when it has a conversation to share.
    Ask(Move),
    Confirm,
    Cancel,
    /// Starts this launcher on the account picked for it; None is the main one.
    Start(usize, Option<String>),
}

pub fn rows(app: &App) -> &[AccountRow] {
    app.panel
        .accounts
        .view
        .as_ref()
        .map_or(&[], |view| view.rows.as_slice())
}

/// Whether there is more than the main account to run a session on.
pub fn offered(app: &App) -> bool {
    rows(app).iter().any(|row| !row.active) || app.panes.iter().any(|pane| pane.account.is_some())
}

/// Whether a new session of `launcher` asks for its account first. Until the accounts are read it asks too, so that it
/// never starts on the main one unasked.
fn asks(app: &App, launcher: usize) -> bool {
    app.settings.account_settings.ask_on_start
        && app.own.can
        && super::LAUNCHERS
            .get(launcher)
            .is_some_and(|(kind, ..)| *kind == Kind::Claude)
        && (offered(app) || app.panel.accounts.view.is_none())
}

/// Starts a launcher the person pressed, or opens the list of accounts when it asks; `project` is the one whose row was
/// pressed.
pub(super) fn start(app: &mut App, launcher: usize, project: Option<String>) -> Task<Msg> {
    if !asks(app, launcher) {
        return super::start_on(app, launcher, Account::Kept);
    }
    app.show_new = false;
    app.sidebar.menu = Some(Menu::Start(launcher, project));
    app.pane_menu = PaneMenu {
        sub: Some(Sub::Account),
        picker: true,
        cursor: 0,
    };
    Task::none()
}

/// What an account is called in a sentence and on a badge.
pub fn name_of(app: &App, account: Option<&str>) -> String {
    let Some(id) = account else {
        return "Main account".into();
    };
    rows(app)
        .iter()
        .find(|row| row.id == id)
        .map_or_else(|| "Its own account".into(), |row| row.name.clone())
}

/// The account a session runs on by itself.
pub(super) fn of(app: &App, session: SessionId) -> Option<String> {
    position(app, session).and_then(|i| app.panes[i].account.clone())
}

fn home(app: &App, id: &str) -> Result<PathBuf, String> {
    let locations = app.locations.accounts.as_ref();
    let locations = locations.ok_or(crate::services::NO_HOME)?;
    homes::home_dir(&locations.accounts_dir(), id)
}

/// The account when it still has its folder. One that was removed gives way to the main account, and that is said.
pub(super) fn still(app: &mut App, account: Option<String>) -> Option<String> {
    let id = account?;
    if home(app, &id).is_ok_and(|home| home.is_dir()) {
        return Some(id);
    }
    app.status =
        "The account this session ran on was removed, so it opened on the main account.".into();
    None
}

fn resumed(args: &[String]) -> Option<&str> {
    args.windows(2)
        .find(|pair| matches!(pair[0].as_str(), "-r" | "--resume"))
        .map(|pair| pair[1].as_str())
}

/// What a dialog's choice means for the start: a named account, or the main one.
pub(super) fn picked(account: Option<String>) -> Account {
    account.map_or(Account::Same(None), Account::Own)
}

/// The config folder a Claude start gets, made ready; None for the main account.
pub(super) fn folder_for(
    app: &mut App,
    account: &Account,
    args: &[String],
) -> Result<Option<String>, String> {
    let id = match account {
        Account::Own(id) => Some(id.clone()),
        Account::Same(id) => still(app, id.clone()),
        Account::Kept => {
            let of = resumed(args).and_then(|id| app.settings.account_of(id));
            let of = of.map(str::to_string);
            still(app, of)
        }
    };
    let Some(id) = id else { return Ok(None) };
    if !app.own.can {
        return Err(format!("{OLD_SERVICE}: a session on its own account."));
    }
    let home = home(app, &id)?;
    let locations = app.locations.accounts.as_ref();
    let locations = locations.ok_or(crate::services::NO_HOME)?;
    homes::prepare(&locations.login, &home)?;
    crate::services::sign_in_home(locations, &id, &home);
    let folder = home
        .to_str()
        .ok_or("The account's folder has no usable name.")?;
    Ok(Some(folder.to_string()))
}

/// Whether a session on this config folder has to sign in first.
pub(super) fn signs_in(folder: &str) -> bool {
    homes::signed_in(Path::new(folder), now_millis()).is_none()
}

/// Whether Claude will ask for a sign-in when a session starts on this account: Dawsha has no login that works.
pub(crate) fn asks_to_sign_in(app: &App, row: &AccountRow) -> bool {
    row.needs_login && matches!(app.own.logins.get(&row.id), Some(None))
}

/// Whether a session waits for the sign-in to its own account, as far as is known.
pub(super) fn signing_in(app: &App, pane: &Pane) -> bool {
    let own = pane.account.as_ref();
    own.is_some_and(|id| app.own.logins.get(id).is_none_or(Option::is_none))
}

/// The supervisor said which config folder a session runs with.
pub(super) fn told(app: &mut App, session: SessionId, folder: &str) {
    let Some(locations) = app.locations.accounts.as_ref() else {
        return;
    };
    let Some(id) = homes::account_of_home(&locations.accounts_dir(), Path::new(folder)) else {
        return;
    };
    match position(app, session) {
        Some(i) => app.panes[i].account = Some(id),
        None => {
            app.own.coming.insert(session, id);
        }
    }
    app.own.looked_at = None;
}

/// Keeps the account of each conversation that runs on its own one. It never changes: on another account it goes on in a copy.
pub(super) fn remember(app: &mut App) {
    let new: Vec<(String, String)> = app
        .panes
        .iter()
        .filter(|pane| pane.kind == Kind::Claude && !pane.ended())
        .filter_map(|pane| pane.agent_session.clone().zip(pane.account.clone()))
        .filter(|(conversation, _)| app.settings.account_of(conversation).is_none())
        .collect();
    if new.is_empty() {
        return;
    }
    change_settings(app, |settings| {
        let kept = &mut settings.conversation_accounts;
        kept.extend(new);
        kept.drain(..kept.len().saturating_sub(REMEMBERED));
    });
}

/// The sessions still running on an account.
pub fn sessions_on(app: &App, id: &str) -> usize {
    let on = |pane: &&Pane| !pane.ended() && pane.account.as_deref() == Some(id);
    app.panes.iter().filter(on).count()
}

/// Why an account cannot be removed now.
pub(super) fn in_use(app: &App, id: &str) -> Option<String> {
    let name = name_of(app, Some(id));
    match sessions_on(app, id) {
        0 => None,
        1 => Some(format!("Close the session that is open on {name} first.")),
        n => Some(format!(
            "Close the {n} sessions that are open on {name} first."
        )),
    }
}

/// Reads who each account's folder is signed in as, off the window's thread, while something shows it.
pub(super) fn tick(app: &mut App, now: Instant) -> Task<Msg> {
    let used: Vec<String> = app
        .panes
        .iter()
        .filter(|pane| !pane.ended())
        .filter_map(|pane| pane.account.clone())
        .collect();
    let listed = app.sidebar.menu.is_some() && app.pane_menu.sub == Some(Sub::Account);
    let dialog = app.start.new.is_some() || app.start.chat.is_some();
    let unread = app.settings.account_settings.ask_on_start && app.panel.accounts.view.is_none();
    let choosing = dialog || listed || unread || app.show_settings;
    if app.own.looking || (used.is_empty() && !choosing) {
        return Task::none();
    }
    let signed_out = |id: &String| app.own.logins.get(id).is_none_or(Option::is_none);
    let every = if choosing || used.iter().any(signed_out) {
        SOON
    } else {
        LATER
    };
    let read = app.own.looked_at;
    if read.is_some_and(|at| now.saturating_duration_since(at) < every) {
        return Task::none();
    }
    // The names and colours, when nothing else has read them.
    let accounts = &app.panel.accounts;
    if accounts.view.is_none() && accounts.refreshed_at.is_none() && !accounts.busy {
        super::panel::accounts_refresh(app, false);
    }
    app.own.looked_at = Some(now);
    let ids = rows(app).iter().map(|row| row.id.clone()).chain(used);
    let folders: HashMap<String, PathBuf> = ids
        .filter_map(|id| home(app, &id).ok().map(|home| (id, home)))
        .collect();
    if folders.is_empty() {
        return Task::none();
    }
    app.own.looking = true;
    crate::work::perform(
        async move {
            let who = |home: &Path| homes::signed_in(home, now_millis()).map(|who| who.email);
            folders
                .into_iter()
                .map(|(id, home)| (id, who(&home)))
                .collect()
        },
        |found| Msg::Own(OwnMsg::Looked(found)),
    )
}

/// Why a session cannot move now.
pub fn move_refused(app: &App, pane: &Pane) -> Option<&'static str> {
    if !app.own.can {
        return Some(OLD_SERVICE);
    }
    match pane.activity {
        Some(RuleState::Working) if !pane.ended() => Some("Wait until this session has finished"),
        Some(RuleState::Blocked) if !pane.ended() => Some("Answer this session's question first"),
        _ => None,
    }
}

pub(super) fn update(app: &mut App, message: OwnMsg) -> Task<Msg> {
    match message {
        OwnMsg::Looked(found) => {
            app.own.looking = false;
            app.own.logins = found;
        }
        OwnMsg::Ask(asked) => {
            app.sidebar.menu = None;
            let Some(i) = position(app, asked.session) else {
                return Task::none();
            };
            if app.panes[i].agent_session.is_none() {
                move_session(app, asked);
            } else {
                app.own.moving = Some(asked);
            }
        }
        OwnMsg::Confirm => {
            if let Some(asked) = app.own.moving.take() {
                move_session(app, asked);
            }
        }
        OwnMsg::Cancel => app.own.moving = None,
        OwnMsg::Start(launcher, to) => {
            app.sidebar.menu = None;
            return super::start_on(app, launcher, picked(to));
        }
    }
    Task::none()
}

/// Starts the session again on the other account, in the same place. Its conversation goes on in a copy, which Claude
/// makes once the person agrees in the session; the original stays with its account.
fn move_session(app: &mut App, asked: Move) {
    let Move { session, to } = asked;
    let Some(i) = position(app, session) else {
        return;
    };
    let pane = &app.panes[i];
    if pane.account == to {
        return;
    }
    // It can have begun to work while the question was open.
    if let Some(why) = move_refused(app, pane) {
        app.status = format!("{why}.");
        return;
    }
    let running = !pane.ended();
    let conversation = pane.agent_session.clone();
    let args = conversation
        .as_deref()
        .map(|id| dawsha_agents::scan::resume_args(dawsha_agents::scan::Agent::Claude, id));
    let cwd = pane.launch.as_ref().map(|launch| launch.cwd.clone());
    let tab = FailedResume {
        old: session,
        cwd: cwd.or_else(|| pane.folder.clone()).unwrap_or_default(),
        copied: conversation.is_some(),
        conversation,
        args: args.unwrap_or_default(),
        account: to,
        reason: String::new(),
    };
    // The folder of an account used for the first time is made here; the start itself only takes one that is there.
    let ready = match &tab.account {
        Some(id) => folder_for(app, &Account::Own(id.clone()), &[]).map(|_| ()),
        None => Ok(()),
    };
    if let Err(why) = ready {
        app.status = why;
        return;
    }
    if account_resume::start(app, tab) && running {
        app.carry_on.limits.cancel(session);
        app.send(Message::Kill { session });
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::services::AccountsLocations;
    use crate::settings::Settings;

    const ID: &str = "2222222222222222";

    #[test]
    fn a_resumed_conversation_goes_back_to_its_account_until_that_is_removed() {
        let root = std::env::temp_dir().join(format!("dawsha-kept-{}", std::process::id()));
        std::fs::create_dir_all(root.join(".claude")).expect("folder");
        let mut app = App::new(None, String::new(), Settings::default());
        app.locations.accounts = Some(AccountsLocations {
            login: dawsha_accounts::LoginPaths {
                config_json: root.join(".claude.json"),
                credentials: root.join(".claude").join(".credentials.json"),
            },
            user_data: root.join("data"),
            api_base: None,
            codex_auth: None,
            agy_accounts: None,
        });
        app.own.can = true;
        app.settings.conversation_accounts = vec![("talk".into(), ID.into())];
        let home = home(&app, ID).expect("home");
        let resume = ["-r".to_string(), "talk".to_string()];
        let other = ["--resume".to_string(), "other".to_string()];

        let own = folder_for(&mut app, &Account::Own(ID.into()), &[]);
        assert_eq!(own, Ok(home.to_str().map(str::to_string)));
        assert_eq!(folder_for(&mut app, &Account::Kept, &resume), own);
        assert_eq!(folder_for(&mut app, &Account::Kept, &other), Ok(None));
        assert_eq!(
            folder_for(&mut app, &Account::Same(None), &resume),
            Ok(None)
        );

        homes::remove(&home).expect("removed");
        app.status.clear();
        assert_eq!(folder_for(&mut app, &Account::Kept, &resume), Ok(None));
        assert!(app.status.contains("was removed"), "{}", app.status);
        // What is left of a temp folder does not fail a test.
        let _ = std::fs::remove_dir_all(&root);
    }
}
