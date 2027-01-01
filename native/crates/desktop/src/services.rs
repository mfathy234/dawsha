//! The work behind the side panel: reading usage and accounts, and changing accounts. Each call builds its service from the
//! locations it is given, so the window can run it on a background task.

use crate::accounts_view::AccountsView;
use crate::agent_accounts::{self, AgentAccountPaths};
use crate::bridge::user_data_dir;
use crate::http::UreqSend;
use crate::mcp_service::McpLocations;
use crate::skills_service::SkillsLocations;
use crate::usage_view::UsageView;
use dawsha_accounts::{
    api_base_from_env, login_paths, AccountVault, AccountsService, AccountsServiceDeps, Cipher,
    HttpSend, LimitEntry, LoginPaths,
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
/// The usage history file inside the Dawsha data folder, shared with Dawsha 1.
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
    /// Codex's `auth.json`, when its home folder is known.
    pub codex_auth: Option<PathBuf>,
    /// Antigravity's `google_accounts.json`, when its home folder is known.
    pub agy_accounts: Option<PathBuf>,
}

impl AccountsLocations {
    /// The folder of the vault and of the accounts' own config folders.
    pub fn accounts_dir(&self) -> PathBuf {
        self.user_data.join(ACCOUNTS_DIR)
    }
}

/// Signs an account's own config folder in with its saved login. When that fails, Claude asks in the session.
pub(crate) fn sign_in_home(loc: &AccountsLocations, id: &str, home: &Path) {
    let mut vault = AccountVault::new(&loc.accounts_dir(), Keystore::open(&loc.user_data));
    let _ = vault
        .load()
        .and_then(|()| dawsha_accounts::sign_in_home(&vault, home, id));
}

/// After an account was removed, its own config folder and sign-in go too. The conversations stay.
pub(crate) fn forget_home(loc: &AccountsLocations, op: &AccountOp, update: &mut AccountsUpdate) {
    let AccountOp::Remove(id) = op else { return };
    let home = dawsha_accounts::homes::home_dir(&loc.accounts_dir(), id);
    if let Err(why) = home.and_then(|home| dawsha_accounts::homes::remove(&home)) {
        update.message = Some(format!("The account was removed. {why}"));
    }
}

/// Reads only the provider identities from these explicit agent config paths.
pub fn read_agent_accounts(loc: &AccountsLocations) -> crate::agent_accounts::AgentAccounts {
    agent_accounts::read(&AgentAccountPaths {
        claude_config: Some(loc.login.config_json.clone()),
        codex_auth: loc.codex_auth.clone(),
        agy_accounts: loc.agy_accounts.clone(),
    })
}

fn with_agent_accounts(mut view: AccountsView, loc: &AccountsLocations) -> AccountsView {
    view.agent_accounts = read_agent_accounts(loc);
    view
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
                codex_auth: dawsha_agents::scan::codex_home().map(|path| path.join("auth.json")),
                agy_accounts: dawsha_agents::scan::agy_home().and_then(|path| {
                    path.parent()
                        .map(|parent| parent.join("google_accounts.json"))
                }),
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
    /// Provider data used to decide whether a near-limit account suggestion is due.
    pub report: Option<dawsha_accounts::AccountsReport>,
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
    /// Begin signing in to another Claude account, keeping the current login for rollback.
    BeginAdd(Option<String>),
    /// Cancel the pending sign-in and restore the login that was in use before it began.
    CancelAdd,
    /// Edit a saved account's label, colour, or switching preference.
    Update {
        /// Account to edit.
        id: String,
        /// Replacement label, already cleaned.
        label: Option<String>,
        /// Replacement colour name.
        color: Option<String>,
        /// Whether the account can be selected for switching.
        enabled: Option<bool>,
    },
    /// Set the saved account display order.
    Reorder(Vec<String>),
}

/// Reads the usage for today and for the last 7 and 30 days.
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
    let month: UsageReport = service.report(&loc.homes, UsageRange::Days30, now, &projects);
    Ok(UsageView::build_with_month(&today, &week, &month))
}

/// Exports usage under the selected, canonical destination folder.
pub fn export_usage(
    locations: Option<&UsageLocations>,
    folder: &Path,
    request: dawsha_usage::service::ExportRequest,
    now: i64,
    folders: &[String],
) -> Result<PathBuf, String> {
    let loc = locations.ok_or_else(|| NO_DATA_FOLDER.to_string())?;
    let root = std::fs::canonicalize(folder)
        .map_err(|_| "The selected export folder could not be opened.".to_string())?;
    if !root.is_dir() {
        return Err("The selected export location is not a folder.".into());
    }
    let mut service = UsageService::new(loc.history.clone());
    service.load();
    let path = service.export(&loc.homes, &root, request, now, &usage_projects(folders))?;
    let saved = std::fs::canonicalize(&path)
        .map_err(|_| "The CSV file could not be verified.".to_string())?;
    if !saved.starts_with(&root) {
        return Err("The CSV file points outside the selected folder.".into());
    }
    Ok(crate::path_utils::plain_path(&saved))
}

/// Opens the folder containing a CSV file that was just exported by this window.
pub fn reveal_usage_export(path: &Path) -> Result<(), String> {
    let file =
        std::fs::canonicalize(path).map_err(|_| "The CSV file could not be found.".to_string())?;
    let file = crate::path_utils::plain_path(&file);
    #[cfg(windows)]
    let result = std::process::Command::new("explorer")
        .arg("/select,")
        .arg(&file)
        .spawn();
    #[cfg(target_os = "macos")]
    let result = std::process::Command::new("open")
        .arg("-R")
        .arg(&file)
        .spawn();
    #[cfg(all(unix, not(target_os = "macos")))]
    let folder = file
        .parent()
        .ok_or_else(|| "The CSV folder could not be found.".to_string())?;
    #[cfg(all(unix, not(target_os = "macos")))]
    let result = std::process::Command::new("xdg-open").arg(folder).spawn();
    result
        .map(|_| ())
        .map_err(|_| "The CSV folder could not be opened.".into())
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
    Ok(with_agent_accounts(AccountsView::build(&report, now), loc))
}

/// Applies one account change and reads the accounts again.
pub fn run_account<H: HttpSend>(
    loc: &AccountsLocations,
    http: H,
    op: &AccountOp,
    now: i64,
) -> Result<AccountsUpdate, String> {
    let mut service = open_accounts(loc, http, Arc::new(move || now));
    let mut update = change_accounts(&mut service, op, now)?;
    forget_home(loc, op, &mut update);
    update.view = with_agent_accounts(update.view, loc);
    Ok(update)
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
        AccountOp::BeginAdd(replace_id) => service.begin_add(replace_id.as_deref())?,
        AccountOp::CancelAdd => service.cancel_add()?,
        AccountOp::Update {
            id,
            label,
            color,
            enabled,
        } => {
            let label = match label {
                Some(value) => {
                    Some(dawsha_accounts::clean_label(value.as_str()).ok_or_else(|| {
                        "The account name contains an invalid character.".to_string()
                    })?)
                }
                None => None,
            };
            if color
                .as_deref()
                .is_some_and(|value| !dawsha_accounts::ACCOUNT_COLORS.contains(&value))
            {
                return Err("Choose one of the listed account colours.".to_string());
            }
            service.update(
                id,
                dawsha_accounts::AccountPatch {
                    label,
                    color: color.clone(),
                    enabled: *enabled,
                },
            )?
        }
        AccountOp::Reorder(ids) => service.reorder(ids)?,
    };
    Ok(AccountsUpdate {
        report: Some(changed.report.clone()),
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
        report: Some(report.clone()),
        view: AccountsView::build(&report, now),
        message: None,
        claude_limits: service.current_limits(),
    })
}

/// Reads saved accounts without requesting any usage limits.
pub fn read_accounts<C: Cipher, H: HttpSend>(
    service: &mut AccountsService<C, H>,
    now: i64,
) -> Result<AccountsUpdate, String> {
    service.init()?;
    let report = service.report()?;
    Ok(AccountsUpdate {
        view: AccountsView::build(&report, now),
        report: Some(report),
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
            report: None,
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
        vault: AccountVault::new(&loc.accounts_dir(), Keystore::open(&loc.user_data)),
        store: dawsha_accounts::live_store(&loc.login),
        paths: loc.login.clone(),
        unsupported: None,
        usage: Some(http),
        api_base: loc.api_base.clone(),
        now: Box::new(move || now()),
    };
    AccountsService::new(deps)
}

const DPAPI_RECORD: &[u8] = b"DWSHDPAPI1";

enum KeystoreMode {
    #[cfg_attr(target_os = "macos", allow(dead_code))]
    LocalState(Box<dyn Cipher>),
    NativeDpapi,
    #[cfg_attr(target_os = "macos", allow(dead_code))]
    Failed(String),
}

/// Encrypts saved logins with the Dawsha 1 key or, for new installs, Windows DPAPI.
pub struct Keystore(KeystoreMode);

impl Keystore {
    /// Opens the Dawsha 1 key when `Local State` exists; uses DPAPI only when it is absent.
    pub fn open(user_data: &Path) -> Self {
        #[cfg(windows)]
        {
            let path = dawsha_accounts::local_state_path(user_data);
            match std::fs::symlink_metadata(&path) {
                Ok(_) => match dawsha_accounts::LocalStateCipher::from_local_state(&path) {
                    Ok(cipher) => Self(KeystoreMode::LocalState(Box::new(cipher))),
                    Err(error) => Self(KeystoreMode::Failed(error)),
                },
                Err(error) if error.kind() == std::io::ErrorKind::NotFound => {
                    Self(KeystoreMode::NativeDpapi)
                }
                Err(_) => Self(KeystoreMode::Failed(
                    "Dawsha 1's Local State file could not be checked.".into(),
                )),
            }
        }
        #[cfg(target_os = "macos")]
        {
            let _ = user_data;
            Self(KeystoreMode::NativeDpapi)
        }
        #[cfg(not(any(windows, target_os = "macos")))]
        {
            let _ = user_data;
            Self(KeystoreMode::Failed(
                "Windows secure storage is unavailable on this computer.".into(),
            ))
        }
    }

    #[cfg(not(target_os = "macos"))]
    fn local_state(&self) -> Result<&dyn Cipher, String> {
        match &self.0 {
            KeystoreMode::LocalState(cipher) => Ok(cipher.as_ref()),
            KeystoreMode::NativeDpapi => Err(
                "This login was saved with Dawsha 1's account key, which is not available.".into(),
            ),
            KeystoreMode::Failed(error) => Err(error.clone()),
        }
    }
}

impl Cipher for Keystore {
    fn available(&self) -> bool {
        match &self.0 {
            KeystoreMode::LocalState(cipher) => cipher.available(),
            KeystoreMode::NativeDpapi => true,
            // Let the cipher return the specific Local State failure at save/read time instead of
            // replacing it with the generic "no system keyring" message.
            KeystoreMode::Failed(_) => cfg!(windows),
        }
    }

    fn encrypt(&self, plaintext: &[u8]) -> Result<Vec<u8>, String> {
        match &self.0 {
            // Dawsha 1's `v10` prefix identifies its cipher and keeps this record readable by
            // Dawsha 1's existing safeStorage implementation.
            KeystoreMode::LocalState(cipher) => cipher.encrypt(plaintext),
            KeystoreMode::NativeDpapi => {
                #[cfg(any(windows, target_os = "macos"))]
                {
                    let ciphertext = dawsha_winsafe::protect(plaintext)?;
                    let mut record =
                        Vec::with_capacity(DPAPI_RECORD.len().saturating_add(ciphertext.len()));
                    record.extend_from_slice(DPAPI_RECORD);
                    record.extend_from_slice(&ciphertext);
                    Ok(record)
                }
                #[cfg(not(any(windows, target_os = "macos")))]
                {
                    return Err("Windows secure storage is unavailable on this computer.".into());
                }
            }
            KeystoreMode::Failed(error) => Err(error.clone()),
        }
    }

    fn decrypt(&self, ciphertext: &[u8]) -> Result<Vec<u8>, String> {
        if let Some(body) = ciphertext.strip_prefix(DPAPI_RECORD) {
            #[cfg(any(windows, target_os = "macos"))]
            return dawsha_winsafe::unprotect(body);
            #[cfg(not(any(windows, target_os = "macos")))]
            {
                let _ = body;
                return Err("Windows secure storage is unavailable on this computer.".into());
            }
        }
        if ciphertext.starts_with(b"v10") {
            #[cfg(target_os = "macos")]
            return dawsha_winsafe::unprotect_dawsha_1(ciphertext);
            #[cfg(not(target_os = "macos"))]
            return self.local_state()?.decrypt(ciphertext);
        }
        Err("The saved login has an unsupported encryption format.".into())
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
