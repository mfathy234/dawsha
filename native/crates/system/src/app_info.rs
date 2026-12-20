//! App information the window reads at start: agent and shell commands, home and data folders, and the version.

use std::collections::HashMap;
use std::path::{Path, PathBuf};

/// Environment variables, as a map so tests can supply their own.
pub type Env = HashMap<String, String>;

/// What the window learns about the environment at start.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct AppInfo {
    pub claude_command: String,
    pub codex_command: String,
    pub shell_command: String,
    pub home: PathBuf,
    /// The app's data folder, supplied by the build.
    pub user_data: PathBuf,
    pub version: String,
    /// False when the environment turns off opening Home at start. Absent otherwise.
    pub home_on_start: Option<bool>,
}

/// The values app info is built from. Platform, folders and build version come from the caller.
#[derive(Clone, Debug)]
pub struct AppInfoInput<'a> {
    pub platform: &'a str,
    pub env: &'a Env,
    pub home: PathBuf,
    pub user_data: PathBuf,
    /// The version the build was packaged with, used when DAWSHA_APP_VERSION is not set.
    pub build_version: &'a str,
}

/// Builds app info the way the Electron app does.
pub fn app_info(input: &AppInfoInput<'_>) -> AppInfo {
    AppInfo {
        claude_command: claude_command(input.platform, input.env),
        codex_command: codex_command(input.env),
        shell_command: shell_command(input.platform, input.env),
        home: input.home.clone(),
        user_data: input.user_data.clone(),
        version: env_value(input.env, "DAWSHA_APP_VERSION")
            .unwrap_or(input.build_version)
            .to_owned(),
        home_on_start: (env_value(input.env, "DAWSHA_HOME_ON_START") == Some("0")).then_some(false),
    }
}

fn env_value<'a>(env: &'a Env, key: &str) -> Option<&'a str> {
    env.get(key)
        .map(String::as_str)
        .filter(|value| !value.is_empty())
}

/// The Claude Code executable: an override, or `claude.exe` on Windows and `claude` elsewhere.
pub fn claude_command(platform: &str, env: &Env) -> String {
    env_value(env, "DAWSHA_CLAUDE_COMMAND")
        .map(str::to_owned)
        .unwrap_or_else(|| {
            if platform == "win32" {
                "claude.exe"
            } else {
                "claude"
            }
            .into()
        })
}

/// The Codex executable: an override, or `codex`.
pub fn codex_command(env: &Env) -> String {
    env_value(env, "DAWSHA_CODEX_COMMAND")
        .unwrap_or("codex")
        .to_owned()
}

/// The shell new terminals start: an override, the login shell on macOS and Linux, or PowerShell 7 when it is on PATH.
pub fn shell_command(platform: &str, env: &Env) -> String {
    if let Some(shell) = env_value(env, "DAWSHA_SHELL") {
        return shell.to_owned();
    }
    match platform {
        "darwin" => env_value(env, "SHELL").unwrap_or("/bin/zsh").to_owned(),
        "linux" => env_value(env, "SHELL").unwrap_or("/bin/bash").to_owned(),
        _ if on_path("pwsh.exe", env) => "pwsh.exe".into(),
        _ => "powershell.exe".into(),
    }
}

/// Whether a file with this name sits in one of the PATH folders.
fn on_path(name: &str, env: &Env) -> bool {
    let path = env.get("PATH").or_else(|| env.get("Path"));
    path.is_some_and(|path| {
        path.split(';')
            .filter(|dir| !dir.is_empty())
            .any(|dir| Path::new(dir).join(name).is_file())
    })
}

/// The current user's home folder: USERPROFILE first, then HOME.
pub fn home_dir() -> Option<PathBuf> {
    std::env::var_os("USERPROFILE")
        .filter(|value| !value.is_empty())
        .or_else(|| std::env::var_os("HOME").filter(|value| !value.is_empty()))
        .map(PathBuf::from)
}

/// The current process environment, ready for `AppInfoInput`.
pub fn process_env() -> Env {
    std::env::vars().collect()
}
