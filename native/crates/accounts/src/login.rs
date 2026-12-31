//! Claude Code's live login: the credential file, the `oauthAccount` block of its config, and who is signed in.

use crate::agents::claude_plan;
use crate::claude_config::{read_snapshot, save_atomically};
use serde_json::{Map, Value};
use std::fs;
use std::io::Write;
use std::path::{Path, PathBuf};
use std::time::Duration;

/// Where Claude Code keeps its login.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct LoginPaths {
    /// The global config holding `oauthAccount` (who is signed in).
    pub config_json: PathBuf,
    /// The credential file.
    pub credentials: PathBuf,
}

/// Resolves Claude paths like Dawsha 1 does: `DAWSHA_CLAUDE_HOME` (or `CLAUDE_CONFIG_DIR`) holds both files;
/// otherwise the config sits in the home folder and the credentials in `~/.claude`.
pub fn login_paths(
    home: &Path,
    dawsha_claude_home: Option<&Path>,
    claude_config_dir: Option<&Path>,
) -> LoginPaths {
    if let Some(dir) = dawsha_claude_home.or(claude_config_dir) {
        LoginPaths {
            config_json: dir.join(".claude.json"),
            credentials: dir.join(".credentials.json"),
        }
    } else {
        LoginPaths {
            config_json: home.join(".claude.json"),
            credentials: home.join(".claude").join(".credentials.json"),
        }
    }
}

/// Reads and writes the credential Claude Code uses. The text is opaque: it is only stored and put back.
pub trait CredentialStore {
    /// The current credential text; None when there is none or it is blank.
    fn read(&self) -> Option<String>;
    /// Replaces the credential text.
    fn write(&self, text: &str) -> Result<(), String>;
    /// Removes the credential.
    fn clear(&self) -> Result<(), String>;
}

/// The credential file Claude Code reads on Windows and Linux.
pub struct FileCredentialStore {
    path: PathBuf,
}

impl FileCredentialStore {
    /// Wraps the credential file at `path`.
    pub fn new(path: &Path) -> Self {
        Self {
            path: path.to_path_buf(),
        }
    }
}

impl CredentialStore for FileCredentialStore {
    fn read(&self) -> Option<String> {
        read_credentials(&self.path)
    }
    fn write(&self, text: &str) -> Result<(), String> {
        write_credentials(&self.path, text)
    }
    fn clear(&self) -> Result<(), String> {
        match fs::remove_file(&self.path) {
            Ok(()) => Ok(()),
            Err(error) if error.kind() == std::io::ErrorKind::NotFound => Ok(()),
            Err(_) => Err("The Claude login file could not be removed.".to_string()),
        }
    }
}

/// Where Claude Code keeps the login it uses now: the keychain on macOS, the credential file elsewhere.
pub fn live_store(paths: &LoginPaths) -> Box<dyn CredentialStore> {
    #[cfg(target_os = "macos")]
    if let Some(store) = crate::keychain::KeychainCredentialStore::live(paths) {
        return Box::new(store);
    }
    Box::new(FileCredentialStore::new(&paths.credentials))
}

/// Where Claude Code keeps the login of a config folder of its own.
pub fn folder_store(folder: &Path) -> Box<dyn CredentialStore> {
    // With a Claude folder of its own, as in tests, Dawsha leaves the person's keychain alone.
    #[cfg(target_os = "macos")]
    if std::env::var_os("DAWSHA_CLAUDE_HOME").is_none_or(|value| value.is_empty()) {
        return Box::new(crate::keychain::KeychainCredentialStore::of_folder(folder));
    }
    Box::new(FileCredentialStore::new(&folder.join(".credentials.json")))
}

/// Reads a credential file as opaque UTF-8 text; missing and blank files return `None`.
pub fn read_credentials(path: &Path) -> Option<String> {
    fs::read_to_string(path)
        .ok()
        .filter(|text| !text.trim().is_empty())
}

/// Writes credentials through a temporary file, with restrictive Unix permissions where supported.
/// Windows can briefly lock a file another process is reading, so the rename is retried a few times.
pub fn write_credentials(path: &Path, text: &str) -> Result<(), String> {
    let parent = path
        .parent()
        .ok_or_else(|| "The credential path has no parent folder.".to_string())?;
    fs::create_dir_all(parent)
        .map_err(|_| "The credential folder could not be created.".to_string())?;
    let temp = path.with_extension("dawsha-tmp");
    let mut options = fs::OpenOptions::new();
    options.write(true).create(true).truncate(true);
    #[cfg(unix)]
    {
        use std::os::unix::fs::OpenOptionsExt;
        options.mode(0o600);
    }
    let mut file = options
        .open(&temp)
        .map_err(|_| "The temporary credential file could not be created.".to_string())?;
    #[cfg(unix)]
    {
        use std::os::unix::fs::PermissionsExt;
        file.set_permissions(fs::Permissions::from_mode(0o600))
            .map_err(|_| "The temporary credential file could not be secured.".to_string())?;
    }
    file.write_all(text.as_bytes())
        .map_err(|_| "The temporary credential file could not be written.".to_string())?;
    file.sync_all()
        .map_err(|_| "The temporary credential file could not be saved.".to_string())?;
    drop(file);
    rename_with_retry(&temp, path).map_err(|_| {
        let _ = fs::remove_file(&temp);
        "The credential file could not be replaced.".to_string()
    })
}

fn rename_with_retry(from: &Path, to: &Path) -> std::io::Result<()> {
    let mut attempt = 0u64;
    loop {
        match fs::rename(from, to) {
            Ok(()) => return Ok(()),
            Err(error) if attempt < 5 && is_busy(&error) => {
                attempt += 1;
                std::thread::sleep(Duration::from_millis(40 * attempt));
            }
            Err(error) => return Err(error),
        }
    }
}

fn is_busy(error: &std::io::Error) -> bool {
    matches!(error.kind(), std::io::ErrorKind::PermissionDenied)
        || matches!(error.raw_os_error(), Some(16 | 32 | 5))
}

/// Who an `oauthAccount` block says is signed in.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Identity {
    /// Login email, trimmed.
    pub email: String,
    /// Organization name, when given.
    pub organization_name: Option<String>,
    /// Organization identifier, when given.
    pub organization_id: Option<String>,
    /// Plan label, when recognised.
    pub plan: Option<String>,
}

/// The identity an `oauthAccount` block names; None without an email.
pub fn identity_of(oauth: Option<&Map<String, Value>>) -> Option<Identity> {
    let oauth = oauth?;
    let text = |key: &str| {
        oauth
            .get(key)
            .and_then(Value::as_str)
            .map(str::trim)
            .filter(|item| !item.is_empty())
            .map(str::to_string)
    };
    let email = text("emailAddress")?;
    Some(Identity {
        email,
        organization_name: text("organizationName"),
        organization_id: text("organizationUuid"),
        plan: claude_plan(oauth),
    })
}

/// Reads the `oauthAccount` object from Claude's config; a missing or unreadable config is None.
pub fn read_oauth_account(config_json: &Path) -> Option<Map<String, Value>> {
    let text = fs::read_to_string(config_json).ok()?;
    serde_json::from_str::<Value>(&text)
        .ok()?
        .get("oauthAccount")
        .and_then(Value::as_object)
        .cloned()
}

const CONFIG_SAVE_ATTEMPTS: u64 = 6;
const CONFIG_LEFT_ALONE: &str = "Claude’s config file could not be read, so it was left alone.";
const CONFIG_KEPT_CHANGING: &str =
    "Claude kept changing its config file, so the switch was not finished.";

/// Replaces only the `oauthAccount` key of Claude's config (or removes it when `oauth` is None). Every other key stays.
/// Claude Code writes this file often, so a save that loses the race is read and tried again.
pub fn write_oauth_account(
    config_json: &Path,
    oauth: Option<&Map<String, Value>>,
) -> Result<(), String> {
    write_oauth_account_observing(config_json, oauth, &mut |_| {})
}

/// Same as `write_oauth_account`, but `after_read` runs with the attempt number once the config is read and before it is
/// saved, so a caller can stand in for Claude Code writing the file in between.
pub fn write_oauth_account_observing(
    config_json: &Path,
    oauth: Option<&Map<String, Value>>,
    after_read: &mut dyn FnMut(u64),
) -> Result<(), String> {
    for attempt in 0..CONFIG_SAVE_ATTEMPTS {
        if save_oauth_once(config_json, oauth, attempt, after_read)? {
            return Ok(());
        }
        std::thread::sleep(Duration::from_millis(60 * (attempt + 1)));
    }
    Err(CONFIG_KEPT_CHANGING.to_string())
}

/// One read-merge-save pass. Ok(false) means the file changed before the save and the caller should try again.
fn save_oauth_once(
    config_json: &Path,
    oauth: Option<&Map<String, Value>>,
    attempt: u64,
    after_read: &mut dyn FnMut(u64),
) -> Result<bool, String> {
    match fs::metadata(config_json) {
        Err(error) if error.kind() == std::io::ErrorKind::NotFound => {
            if let Some(value) = oauth {
                create_config(config_json, value)?;
            }
            return Ok(true);
        }
        Err(_) => return Err(CONFIG_LEFT_ALONE.to_string()),
        Ok(_) => {}
    }
    let snapshot = read_snapshot(config_json).ok_or_else(|| CONFIG_LEFT_ALONE.to_string())?;
    after_read(attempt);
    let mut config = parse_config(&snapshot.text)?;
    match oauth {
        Some(value) => {
            config.insert("oauthAccount".into(), Value::Object(value.clone()));
        }
        None => {
            config.shift_remove("oauthAccount");
        }
    }
    let text = serde_json::to_string_pretty(&Value::Object(config))
        .map_err(|_| "Claude's config could not be serialized.".to_string())?;
    Ok(save_atomically(config_json, &text, &snapshot).is_ok())
}

fn parse_config(text: &str) -> Result<Map<String, Value>, String> {
    serde_json::from_str::<Value>(text)
        .map_err(|_| CONFIG_LEFT_ALONE.to_string())?
        .as_object()
        .cloned()
        .ok_or_else(|| "Claude's config file is not an object.".to_string())
}

fn create_config(config_json: &Path, oauth: &Map<String, Value>) -> Result<(), String> {
    if let Some(parent) = config_json.parent() {
        fs::create_dir_all(parent)
            .map_err(|_| "The config folder could not be created.".to_string())?;
    }
    let mut config = Map::new();
    config.insert("oauthAccount".into(), Value::Object(oauth.clone()));
    let text = serde_json::to_string_pretty(&Value::Object(config))
        .map_err(|_| "Claude's config could not be serialized.".to_string())?;
    fs::write(config_json, text).map_err(|_| "Claude's config could not be written.".to_string())
}
