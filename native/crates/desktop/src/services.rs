//! The work behind the side panel: reading usage and accounts, and changing accounts. Each call builds its service from the
//! locations it is given, so the window can run it on a background task.

use crate::accounts_view::AccountsView;
use crate::bridge::user_data_dir;
use crate::http::UreqSend;
use crate::mcp_service::McpLocations;
use crate::skills_service::SkillsLocations;
use crate::usage_view::UsageView;
use dawsha_accounts::{
    api_base_from_env, login_paths, AccountVault, AccountsService, AccountsServiceDeps, Cipher,
    FileCredentialStore, HttpSend, LimitEntry, LoginPaths,
};
use dawsha_mcp::mcp_paths;
use dawsha_sessions::SessionHomes;
use dawsha_skills::{SkillHomes, SkillLocations};
use dawsha_usage::report::UsageReport;
use dawsha_usage::scan::Homes;
use dawsha_usage::service::UsageService;
use dawsha_usage::window::UsageRange;
use std::path::{Path, PathBuf};
use std::sync::Arc;

/// The sentence shown when the home folder cannot be found.
pub(crate) const NO_HOME: &str = "Could not find your home folder.";
/// The sentence shown when the Dawsha data folder cannot be found.
const NO_DATA_FOLDER: &str = "Could not find the Dawsha data folder.";
/// The account vault's folder inside the Dawsha data folder.
const ACCOUNTS_DIR: &str = "accounts";
/// The usage history file inside the Dawsha data folder, shared with the Electron app.
const USAGE_HISTORY_FILE: &str = "usage-history.json";
/// The environment variable that overrides Claude's home folder.
const CLAUDE_HOME_VAR: &str = "DAWSHA_CLAUDE_HOME";
/// The environment variable that Claude Code uses as its config folder.
const CLAUDE_CONFIG_VAR: &str = "CLAUDE_CONFIG_DIR";
/// The environment variable that overrides the Claude API address.
const API_BASE_VAR: &str = "DAWSHA_CLAUDE_API_BASE";
/// The environment variable that overrides the Codex home folder.
const CODEX_HOME_VAR: &str = "DAWSHA_CODEX_HOME";
/// The environment variable that overrides the shared agents folder.
const SHARED_HOME_VAR: &str = "DAWSHA_SHARED_HOME";

/// Where the usage data lives: the agents' folders and the usage history.
#[derive(Clone, Debug)]
pub struct UsageLocations {
    /// The agents' session folders.
    pub homes: Homes,
    /// The saved usage history.
    pub history: PathBuf,
}

/// Where the accounts live: Claude Code's login files and the Dawsha account vault.
#[derive(Clone, Debug, PartialEq)]
pub struct AccountsLocations {
    /// Claude Code's config and credential files.
    pub login: LoginPaths,
    /// The Dawsha data folder; the vault sits in its `accounts` folder.
    pub user_data: PathBuf,
    /// The Claude API address, when overridden.
    pub api_base: Option<String>,
}

/// Every place the side panel reads from. None means the folder could not be found.
#[derive(Clone, Debug, Default)]
pub struct Locations {
    /// Usage data, or None when the Dawsha data folder is unknown.
    pub usage: Option<UsageLocations>,
    /// Accounts data, or None when the home or data folder is unknown.
    pub accounts: Option<AccountsLocations>,
    /// Skill folders, or None when the home folder is unknown.
    pub skills: Option<SkillsLocations>,
    /// Where the agents keep their session logs, or None when the home folder is unknown.
    pub sessions: Option<SessionHomes>,
    /// The MCP config files, or None when the home folder is unknown.
    pub mcp: Option<McpLocations>,
}

impl Locations {
    /// The places as the app finds them from the environment. Only paths are worked out here; no file is read.
    pub fn from_env() -> Self {
        let data = user_data_dir();
        let home = env_path("USERPROFILE").or_else(|| env_path("HOME"));
        let usage = data.as_ref().map(|dir| UsageLocations {
            homes: Homes::from_env(),
            history: dir.join(USAGE_HISTORY_FILE),
        });
        let skills = home.as_deref().map(skills_locations);
        let mcp = home.as_deref().map(|home| McpLocations {
            paths: mcp_paths(
                home,
                env_path(CLAUDE_HOME_VAR)
                    .or_else(|| env_path(CLAUDE_CONFIG_VAR))
                    .as_deref(),
                env_path(CODEX_HOME_VAR).as_deref(),
            ),
            home: home.to_path_buf(),
        });
        let accounts = match (home, data) {
            (Some(home), Some(user_data)) => Some(AccountsLocations {
                login: login_paths(
                    &home,
                    env_path(CLAUDE_HOME_VAR).as_deref(),
                    env_path(CLAUDE_CONFIG_VAR).as_deref(),
                ),
                user_data,
                api_base: api_base_from_env(std::env::var(API_BASE_VAR).ok().as_deref()),
            }),
            _ => None,
        };
        let sessions = SessionHomes::from_env();
        Self {
            usage,
            accounts,
            skills,
            sessions,
            mcp,
        }
    }
}

/// What an account action leaves behind: the accounts to show, and a sentence when there is one.
#[derive(Clone, Debug, PartialEq)]
pub struct AccountsUpdate {
    /// The accounts after the action.
    pub view: AccountsView,
    /// The sentence to show under the list, when there is one.
    pub message: Option<String>,
    /// The active account's newest limit reading, which the Missions engine checks before it starts a worker.
    pub claude_limits: Option<LimitEntry>,
}

/// A change to the saved accounts. Switch and Remove name the account by its id.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum AccountOp {
    /// Save the login Claude Code is using now.
    Save,
    /// Make the saved account with this id the one Claude Code uses.
    Switch(String),
    /// Forget the saved account with this id.
    Remove(String),
}

/// Reads the usage for today and for the last 7 days.
pub fn load_usage(
    locations: Option<&UsageLocations>,
    now: i64,
    folders: &[String],
) -> Result<UsageView, String> {
    let loc = locations.ok_or_else(|| NO_DATA_FOLDER.to_string())?;
    let projects = usage_projects(folders);
    let mut service = UsageService::new(loc.history.clone());
    service.load();
    let today: UsageReport = service.report(&loc.homes, UsageRange::Today, now, &projects);
    let week: UsageReport = service.report(&loc.homes, UsageRange::Days7, now, &projects);
    Ok(UsageView::build(&today, &week))
}

/// The usage report's projects: one per folder, named after its last path part. The window has
/// no project list yet, so the recent folders stand in for it.
pub fn usage_projects(folders: &[String]) -> Vec<dawsha_usage::agent::Project> {
    folders
        .iter()
        .filter(|folder| !folder.trim().is_empty())
        .map(|folder| {
            let trimmed = folder.trim_end_matches(['\\', '/']);
            let name = trimmed
                .rsplit(['\\', '/'])
                .next()
                .filter(|n| !n.is_empty())
                .unwrap_or(trimmed);
            dawsha_usage::agent::Project {
                id: folder.clone(),
                name: name.to_string(),
                folder: folder.clone(),
            }
        })
        .collect()
}

/// The clock the accounts service and its views read, in Unix milliseconds.
pub type Clock = Arc<dyn Fn() -> i64 + Send + Sync>;

/// The clock that reads the system time.
pub fn system_clock() -> Clock {
    Arc::new(now_millis)
}

/// Reads the saved accounts and the login Claude Code is using, with `http` for limit fetches.
pub fn load_accounts<H: HttpSend>(
    loc: &AccountsLocations,
    http: H,
    now: i64,
) -> Result<AccountsView, String> {
    let mut service = open_accounts(loc, http, Arc::new(move || now));
    service.init()?;
    let report = service.report()?;
    Ok(AccountsView::build(&report, now))
}

/// Applies one account change and reads the accounts again.
pub fn run_account<H: HttpSend>(
    loc: &AccountsLocations,
    http: H,
    op: &AccountOp,
    now: i64,
) -> Result<AccountsUpdate, String> {
    let mut service = open_accounts(loc, http, Arc::new(move || now));
    change_accounts(&mut service, op, now)
}

/// Applies one account change through a service that stays open, then reads the accounts again.
pub fn change_accounts<C: Cipher, H: HttpSend>(
    service: &mut AccountsService<C, H>,
    op: &AccountOp,
    now: i64,
) -> Result<AccountsUpdate, String> {
    service.init()?;
    let changed = match op {
        AccountOp::Save => service.save_current()?,
        AccountOp::Switch(id) => service.switch_to(id)?,
        AccountOp::Remove(id) => service.remove(id)?,
    };
    Ok(AccountsUpdate {
        view: AccountsView::build(&changed.report, now),
        message: changed.message,
        claude_limits: service.current_limits(),
    })
}

/// Reads the accounts through a service that stays open, first fetching the limits that are due (all of them when `force`).
pub fn refresh_accounts<C: Cipher, H: HttpSend>(
    service: &mut AccountsService<C, H>,
    force: bool,
    now: i64,
) -> Result<AccountsUpdate, String> {
    service.init()?;
    service.refresh_limits(force)?;
    let report = service.report()?;
    Ok(AccountsUpdate {
        view: AccountsView::build(&report, now),
        message: None,
        claude_limits: service.current_limits(),
    })
}

/// Loads the accounts for the window: a plain read when `op` is None, otherwise the change, with the real HTTP client.
pub fn run_accounts(
    locations: Option<&AccountsLocations>,
    op: Option<&AccountOp>,
    now: i64,
) -> Result<AccountsUpdate, String> {
    let loc = locations.ok_or_else(|| NO_HOME.to_string())?;
    match op {
        None => load_accounts(loc, UreqSend, now).map(|view| AccountsUpdate {
            view,
            message: None,
            claude_limits: None,
        }),
        Some(op) => run_account(loc, UreqSend, op, now),
    }
}

/// An accounts service for these locations that reads its clock from `now`. Nothing is read until it is first used.
pub fn open_accounts<H: HttpSend>(
    loc: &AccountsLocations,
    http: H,
    now: Clock,
) -> AccountsService<Keystore, H> {
    let deps = AccountsServiceDeps {
        vault: AccountVault::new(
            &loc.user_data.join(ACCOUNTS_DIR),
            Keystore::open(&loc.user_data),
        ),
        store: Box::new(FileCredentialStore::new(&loc.login.credentials)),
        paths: loc.login.clone(),
        unsupported: None,
        usage: Some(http),
        api_base: loc.api_base.clone(),
        now: Box::new(move || now()),
    };
    AccountsService::new(deps)
}

/// The cipher for saved logins: Electron's keystore key on Windows. Without it, accounts cannot be saved.
pub struct Keystore(Option<Box<dyn Cipher>>);

impl Keystore {
    pub fn open(user_data: &Path) -> Self {
        #[cfg(windows)]
        {
            Self(
                dawsha_accounts::ElectronCipher::from_user_data(user_data)
                    .ok()
                    .map(|cipher| Box::new(cipher) as Box<dyn Cipher>),
            )
        }
        #[cfg(not(windows))]
        {
            let _ = user_data;
            Self(None)
        }
    }
}

impl Cipher for Keystore {
    fn available(&self) -> bool {
        self.0.as_ref().is_some_and(|cipher| cipher.available())
    }

    fn encrypt(&self, plaintext: &[u8]) -> Result<Vec<u8>, String> {
        self.0
            .as_ref()
            .ok_or_else(|| dawsha_accounts::service::NO_KEYSTORE.to_string())?
            .encrypt(plaintext)
    }

    fn decrypt(&self, ciphertext: &[u8]) -> Result<Vec<u8>, String> {
        self.0
            .as_ref()
            .ok_or_else(|| dawsha_accounts::service::NO_KEYSTORE.to_string())?
            .decrypt(ciphertext)
    }
}

fn skills_locations(home: &Path) -> SkillsLocations {
    let claude = env_path(CLAUDE_HOME_VAR).unwrap_or_else(|| home.join(".claude"));
    let codex = env_path(CODEX_HOME_VAR).unwrap_or_else(|| home.join(".codex"));
    let shared = env_path(SHARED_HOME_VAR).unwrap_or_else(|| home.join(".agents"));
    SkillsLocations {
        locations: SkillLocations {
            claude: claude.clone(),
            codex: codex.clone(),
            shared,
            projects: Vec::new(),
        },
        homes: SkillHomes { claude, codex },
    }
}

fn env_path(name: &str) -> Option<PathBuf> {
    std::env::var_os(name)
        .filter(|value| !value.is_empty())
        .map(PathBuf::from)
}

/// The current time in Unix milliseconds, as the services take it.
pub fn now_millis() -> i64 {
    std::time::SystemTime::now()
        .duration_since(std::time::UNIX_EPOCH)
        .map_or(0, |elapsed| {
            i64::try_from(elapsed.as_millis()).unwrap_or(i64::MAX)
        })
}
