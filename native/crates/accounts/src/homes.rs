//! One Claude config folder per account, so a session can stay on its own account while others use another one.
//!
//! History, skills and settings are shared with Claude's main folder. The login is the account's saved one: see
//! `shared_login`, which signs the folder in and keeps it on the newest login.

use crate::claude_config::{read_snapshot, save_atomically};
use crate::login::{folder_store, identity_of, read_oauth_account, Identity, LoginPaths};
use crate::vault::validate_id;
use serde_json::{Map, Value};
use std::fs;
use std::io::ErrorKind;
use std::path::{Path, PathBuf};
use std::time::Duration;

/// Folder in the accounts folder that holds one Claude config folder per account.
const HOMES_DIR: &str = "homes";
/// What a conversation needs to be found again from any account. Made in the main folder when missing.
const HISTORY: [&str; 5] = ["projects", "sessions", "file-history", "plans", "tasks"];
/// What the person set up for Claude. Shared when the main folder has it.
const SHARED: [&str; 11] = [
    "todos",
    "ide",
    "skills",
    "agents",
    "commands",
    "rules",
    "plugins",
    "output-styles",
    "themes",
    "workflows",
    "agent-memory",
];
/// The parts of Claude's config a new folder starts with. An allow-list: the rest can describe the main account.
const SEEDED: [&str; 7] = [
    "hasCompletedOnboarding",
    "lastOnboardingVersion",
    "installMethod",
    "autoUpdates",
    "autoUpdatesProtectedForNative",
    "migrationVersion",
    "bypassPermissionsModeAccepted",
];
/// Variables that would sign the session in some other way than the folder's own login, or move it to another folder.
pub const LOGIN_OVERRIDES: [&str; 4] = [
    "ANTHROPIC_API_KEY",
    "ANTHROPIC_AUTH_TOKEN",
    "CLAUDE_CODE_OAUTH_TOKEN",
    "CLAUDE_CONFIG_DIR",
];
const SAVE_ATTEMPTS: u64 = 6;

/// The Claude config folder of a saved account, inside Dawsha's `accounts` folder.
pub fn home_dir(accounts_dir: &Path, id: &str) -> Result<PathBuf, String> {
    validate_id(id)?;
    Ok(accounts_dir.join(HOMES_DIR).join(id))
}

/// The account a config folder belongs to; None for a folder [`home_dir`] did not name.
pub fn account_of_home(accounts_dir: &Path, folder: &Path) -> Option<String> {
    let id = folder.file_name()?.to_str()?;
    (home_dir(accounts_dir, id).ok()? == folder).then(|| id.to_string())
}

/// Makes the folder ready for a session, or brings it up to date. Safe to repeat, also while a session uses it.
pub fn prepare(main: &LoginPaths, home: &Path) -> Result<(), String> {
    let main_dir = main
        .credentials
        .parent()
        .ok_or("Claude's folder could not be found.")?;
    fs::create_dir_all(home).map_err(|_| "The account's folder could not be created.")?;
    link_shared(main_dir, home)?;
    copy_settings(main_dir, home)?;
    copy_file(main_dir, home, "keybindings.json")?;
    write_if_changed(&home.join("CLAUDE.md"), import_line(main_dir).as_bytes())?;
    merge_config(&main.config_json, &home.join(".claude.json"))
}

/// Who the folder is signed in as; None when nobody is, or when the sign-in has ended.
pub fn signed_in(home: &Path, now_ms: i64) -> Option<Identity> {
    let credentials: Value = serde_json::from_str(&folder_store(home).read()?).ok()?;
    let oauth = credentials.get("claudeAiOauth")?;
    let ended = oauth
        .get("refreshTokenExpiresAt")
        .and_then(Value::as_i64)
        .is_some_and(|end| end <= now_ms);
    if ended {
        return None;
    }
    identity_of(read_oauth_account(&home.join(".claude.json")).as_ref())
}

/// Deletes the folder and its sign-in. The links go first, so nothing in Claude's main folder is touched.
pub fn remove(home: &Path) -> Result<(), String> {
    let failed = |_| "The account's folder could not be removed.".to_string();
    #[cfg(target_os = "macos")]
    folder_store(home).clear()?;
    let entries = match fs::read_dir(home) {
        Ok(entries) => entries,
        Err(error) if error.kind() == ErrorKind::NotFound => return Ok(()),
        Err(error) => return Err(failed(error)),
    };
    for entry in entries {
        let path = entry.map_err(failed)?.path();
        if is_link(&path) {
            fs::remove_dir(&path)
                .or_else(|_| fs::remove_file(&path))
                .map_err(failed)?;
        }
    }
    fs::remove_dir_all(home).map_err(failed)
}

fn is_link(path: &Path) -> bool {
    fs::symlink_metadata(path).is_ok_and(|meta| meta.is_symlink())
}

fn link_shared(main_dir: &Path, home: &Path) -> Result<(), String> {
    for name in HISTORY {
        fs::create_dir_all(main_dir.join(name))
            .map_err(|_| format!("Claude's {name} folder could not be created."))?;
    }
    let missing: Vec<&str> = HISTORY
        .into_iter()
        .chain(SHARED)
        .filter(|name| main_dir.join(name).is_dir())
        .filter(|name| fs::symlink_metadata(home.join(name)).is_err())
        .collect();
    if !missing.is_empty() {
        link_folders(main_dir, home, &missing)?;
    }
    // A conversation written to a folder of its own would be missing everywhere else.
    match HISTORY
        .iter()
        .find(|name| !same_folder(main_dir, home, name))
    {
        Some(name) => Err(format!(
            "The account's {name} folder is not linked to Claude's main folder."
        )),
        None => Ok(()),
    }
}

fn same_folder(main_dir: &Path, home: &Path, name: &str) -> bool {
    match (
        fs::canonicalize(main_dir.join(name)),
        fs::canonicalize(home.join(name)),
    ) {
        (Ok(main), Ok(own)) => main == own,
        _ => false,
    }
}

/// Junctions, because symbolic links need admin rights. One `cmd.exe` makes them all: starting it is the slow part.
#[cfg(windows)]
fn link_folders(main_dir: &Path, home: &Path, names: &[&str]) -> Result<(), String> {
    use std::os::windows::process::CommandExt;
    const CREATE_NO_WINDOW: u32 = 0x0800_0000;
    let failed = || "The account's folder could not be linked to Claude's main folder.".to_string();
    let main_dir = std::path::absolute(main_dir).map_err(|_| failed())?;
    let target = main_dir.to_str().ok_or_else(failed)?;
    // Either character would let the path change what cmd.exe runs.
    if target.contains(['"', '%']) {
        return Err(failed());
    }
    let line: Vec<String> = names
        .iter()
        .map(|name| format!("mklink /J \"{name}\" \"{target}\\{name}\""))
        .collect();
    let shell = std::env::var_os("ComSpec").unwrap_or_else(|| "cmd.exe".into());
    let done = std::process::Command::new(shell)
        .args(["/d", "/v:off", "/s", "/c"])
        .raw_arg(format!("\"{}\"", line.join(" && ")))
        .current_dir(home)
        .creation_flags(CREATE_NO_WINDOW)
        .stdin(std::process::Stdio::null())
        .output()
        .map_err(|_| failed())?;
    done.status.success().then_some(()).ok_or_else(failed)
}

#[cfg(unix)]
fn link_folders(main_dir: &Path, home: &Path, names: &[&str]) -> Result<(), String> {
    names.iter().try_for_each(|name| {
        std::os::unix::fs::symlink(main_dir.join(name), home.join(name)).map_err(|_| {
            "The account's folder could not be linked to Claude's main folder.".to_string()
        })
    })
}

/// The main settings, without what would sign the session in some other way.
fn copy_settings(main_dir: &Path, home: &Path) -> Result<(), String> {
    let unreadable = || "Claude's settings file could not be read.".to_string();
    let target = home.join("settings.json");
    let text = match fs::read_to_string(main_dir.join("settings.json")) {
        Ok(text) => text,
        Err(error) if error.kind() == ErrorKind::NotFound => return remove_file(&target),
        Err(_) => return Err(unreadable()),
    };
    let mut settings = parse_object(&text).ok_or_else(unreadable)?;
    settings.shift_remove("apiKeyHelper");
    if let Some(env) = settings.get_mut("env").and_then(Value::as_object_mut) {
        env.retain(|key, _| {
            !LOGIN_OVERRIDES
                .iter()
                .any(|name| name.eq_ignore_ascii_case(key))
        });
    }
    write_if_changed(&target, pretty(settings)?.as_bytes())
}

fn copy_file(main_dir: &Path, home: &Path, name: &str) -> Result<(), String> {
    match fs::read(main_dir.join(name)) {
        Ok(bytes) => write_if_changed(&home.join(name), &bytes),
        Err(error) if error.kind() == ErrorKind::NotFound => remove_file(&home.join(name)),
        Err(_) => Err(format!("Claude's {name} could not be read.")),
    }
}

/// Loads the main instructions file from where it is, so its own imports keep working.
fn import_line(main_dir: &Path) -> String {
    let path = main_dir.join("CLAUDE.md").display().to_string();
    format!("@{}\n", path.replace('\\', "/").replace(' ', "\\ "))
}

/// Seeds a new config from the main one; an existing one only gets the current MCP servers and projects it lacks.
fn merge_config(main: &Path, own: &Path) -> Result<(), String> {
    let unreadable = || "Claude's config file could not be read.".to_string();
    let main = match read_snapshot(main) {
        Some(snapshot) => parse_object(&snapshot.text).ok_or_else(unreadable)?,
        None if main.exists() => return Err(unreadable()),
        None => Map::new(),
    };
    if !own.exists() {
        let mut config: Map<String, Value> = main
            .iter()
            .filter(|(key, _)| SEEDED.contains(&key.as_str()))
            .map(|(key, value)| (key.clone(), value.clone()))
            .collect();
        bring_in(&main, &mut config);
        return write_if_changed(own, pretty(config)?.as_bytes());
    }
    // Claude writes this file often, so a save that loses the race is read and tried again.
    for attempt in 0..SAVE_ATTEMPTS {
        let snapshot = read_snapshot(own).ok_or_else(unreadable)?;
        let before = parse_object(&snapshot.text).ok_or_else(unreadable)?;
        let mut config = before.clone();
        bring_in(&main, &mut config);
        if config == before || save_atomically(own, &pretty(config)?, &snapshot).is_ok() {
            return Ok(());
        }
        std::thread::sleep(Duration::from_millis(60 * (attempt + 1)));
    }
    Err("Claude kept changing the account's config file. Try again.".to_string())
}

fn bring_in(main: &Map<String, Value>, config: &mut Map<String, Value>) {
    match main.get("mcpServers") {
        Some(servers) => config.insert("mcpServers".into(), servers.clone()),
        None => config.shift_remove("mcpServers"),
    };
    let Some(projects) = main.get("projects").and_then(Value::as_object) else {
        return;
    };
    let own = config
        .entry("projects")
        .or_insert_with(|| Value::Object(Map::new()));
    if let Some(own) = own.as_object_mut() {
        for (folder, project) in projects {
            if !own.contains_key(folder) {
                own.insert(folder.clone(), project.clone());
            }
        }
    }
}

fn parse_object(text: &str) -> Option<Map<String, Value>> {
    match serde_json::from_str(text.trim_start_matches('\u{feff}')).ok()? {
        Value::Object(object) => Some(object),
        _ => None,
    }
}

fn pretty(object: Map<String, Value>) -> Result<String, String> {
    serde_json::to_string_pretty(&Value::Object(object))
        .map_err(|_| "The account's settings could not be written.".to_string())
}

/// Written beside the file and renamed, so a running session never reads half of it.
fn write_if_changed(path: &Path, bytes: &[u8]) -> Result<(), String> {
    if fs::read(path).is_ok_and(|now| now == bytes) {
        return Ok(());
    }
    let mut temp = path.as_os_str().to_owned();
    temp.push(crate::claude_config::TEMP_SUFFIX);
    let temp = PathBuf::from(temp);
    fs::write(&temp, bytes)
        .and_then(|()| fs::rename(&temp, path))
        .map_err(|_| {
            let _ = fs::remove_file(&temp);
            "The account's settings could not be written.".to_string()
        })
}

fn remove_file(path: &Path) -> Result<(), String> {
    match fs::remove_file(path) {
        Err(error) if error.kind() != ErrorKind::NotFound => {
            Err("The account's settings could not be written.".to_string())
        }
        _ => Ok(()),
    }
}
