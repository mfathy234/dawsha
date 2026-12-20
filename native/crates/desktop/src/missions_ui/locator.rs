//! Finds the worker CLIs a mission runs: the native program of Claude, Codex or Antigravity. Like the Electron app it never runs an
//! npm `.cmd` shim; it looks for the program the shim points at, and refuses when only the shim is installed.

use std::ffi::OsStr;
use std::path::{Path, PathBuf};

use dawsha_missions::AGENTS;

/// The folders a worker CLI is searched in: the PATH entries first, then the places an installer is known to use.
#[derive(Debug, Clone, PartialEq, Eq, Default)]
pub struct Search {
    /// Whether program names end in `.exe` and npm shims are looked for.
    pub windows: bool,
    /// Absolute PATH entries, in order.
    pub path_dirs: Vec<PathBuf>,
    /// Folders Claude Code's installers use that a GUI app's PATH can miss.
    pub claude_dirs: Vec<PathBuf>,
    /// The folder Antigravity's installer uses.
    pub agy_dirs: Vec<PathBuf>,
}

/// The environment variable that replaces a worker's program, as the window's agent launchers read it.
pub fn override_var(provider: &str) -> Option<&'static str> {
    match provider {
        "claude" => Some("DAWSHA_NATIVE_CLAUDE"),
        "codex" => Some("DAWSHA_NATIVE_CODEX"),
        "agy" => Some("DAWSHA_NATIVE_AGY"),
        _ => None,
    }
}

/// The search folders for this computer: the absolute PATH entries and the installer folders, read through `lookup`.
pub fn search_from_env(
    path: &OsStr,
    lookup: &dyn Fn(&str) -> Option<String>,
    home: Option<&Path>,
) -> Search {
    let path_dirs = std::env::split_paths(path)
        .filter(|dir| dir.is_absolute())
        .collect();
    let value = |name: &str| lookup(name).filter(|v| !v.is_empty()).map(PathBuf::from);
    let home = home.map(Path::to_path_buf).unwrap_or_default();
    let app_data = value("APPDATA").unwrap_or_else(|| home.join("AppData").join("Roaming"));
    let local = value("LOCALAPPDATA").unwrap_or_else(|| home.join("AppData").join("Local"));
    let mut claude_dirs = vec![
        home.join(".local").join("bin"),
        home.join(".claude").join("local"),
        home.join(".claude")
            .join("local")
            .join("node_modules")
            .join(".bin"),
        app_data.join("npm"),
        local.join("pnpm"),
        local.join("Volta").join("bin"),
        home.join(".volta").join("bin"),
    ];
    for name in [
        "npm_config_prefix",
        "NPM_CONFIG_PREFIX",
        "NVM_SYMLINK",
        "FNM_MULTISHELL_PATH",
        "PNPM_HOME",
    ] {
        claude_dirs.extend(value(name));
    }
    claude_dirs.extend(value("VOLTA_HOME").map(|volta| volta.join("bin")));
    Search {
        windows: cfg!(windows),
        path_dirs,
        claude_dirs: dedupe(claude_dirs),
        agy_dirs: vec![local.join("agy").join("bin")],
    }
}

/// The program that runs for a provider. An override (`DAWSHA_NATIVE_*`) must name a program file; otherwise the native
/// program is found in the search folders. Errors are sentences the person can act on.
pub fn locate(
    provider: &str,
    override_value: Option<&str>,
    search: &Search,
) -> Result<PathBuf, String> {
    if !AGENTS.contains(&provider) {
        return Err("Choose Claude, Codex or Antigravity.".into());
    }
    if let Some(value) = override_value.map(str::trim).filter(|v| !v.is_empty()) {
        return locate_override(provider, value, search);
    }
    let found = match provider {
        "claude" => find_claude(search),
        "codex" => find_codex(search),
        _ => find_in(provider, &search.path_dirs, search.windows)
            .or_else(|| find_in(provider, &search.agy_dirs, search.windows)),
    };
    found.ok_or_else(|| missing_message(provider))
}

fn missing_message(provider: &str) -> String {
    if provider == "agy" {
        "Install the Antigravity CLI.".into()
    } else {
        "Install the native worker CLI.".into()
    }
}

fn locate_override(provider: &str, value: &str, search: &Search) -> Result<PathBuf, String> {
    let path = if Path::new(value).is_absolute() || value.contains(['\\', '/']) {
        PathBuf::from(value)
    } else {
        let file = program_name(value, search.windows);
        let dirs = search
            .path_dirs
            .iter()
            .chain(search.claude_dirs.iter())
            .chain(search.agy_dirs.iter());
        dirs.map(|dir| dir.join(&file))
            .find(|candidate| candidate.is_file())
            .ok_or_else(|| {
                format!("Could not find {value} on this computer for the {provider} worker.")
            })?
    };
    if is_script_shim(&path) {
        return Err(format!(
            "The {provider} worker cannot run a script shim. Point its override at the native program, or install it again with npm i -g."
        ));
    }
    if path.is_file() {
        Ok(path)
    } else {
        Err(format!("Could not find {value} for the {provider} worker."))
    }
}

fn is_script_shim(path: &Path) -> bool {
    let ext = path
        .extension()
        .and_then(OsStr::to_str)
        .map(str::to_ascii_lowercase)
        .unwrap_or_default();
    matches!(ext.as_str(), "cmd" | "bat" | "ps1")
}

fn program_name(name: &str, windows: bool) -> String {
    if windows && Path::new(name).extension().is_none() {
        format!("{name}.exe")
    } else {
        name.to_string()
    }
}

fn find_in(provider: &str, dirs: &[PathBuf], windows: bool) -> Option<PathBuf> {
    let file = program_name(provider, windows);
    dirs.iter()
        .map(|dir| dir.join(&file))
        .find(|candidate| candidate.is_file())
}

fn find_claude(search: &Search) -> Option<PathBuf> {
    let dirs: Vec<PathBuf> = search
        .path_dirs
        .iter()
        .chain(search.claude_dirs.iter())
        .cloned()
        .collect();
    if let Some(found) = find_in("claude", &dirs, search.windows) {
        return Some(found);
    }
    if !search.windows {
        return None;
    }
    let shims = ["claude.cmd", "claude.bat", "claude.ps1", "claude"];
    dirs.iter().find_map(|dir| {
        let installed = shims.iter().any(|shim| dir.join(shim).is_file());
        let native = dir
            .join("node_modules")
            .join("@anthropic-ai")
            .join("claude-code")
            .join("bin")
            .join("claude.exe");
        (installed && native.is_file()).then_some(native)
    })
}

fn find_codex(search: &Search) -> Option<PathBuf> {
    if let Some(found) = find_in("codex", &search.path_dirs, search.windows) {
        return Some(found);
    }
    if !search.windows {
        return None;
    }
    let vendor = Path::new("@openai")
        .join("codex-win32-x64")
        .join("vendor")
        .join("x86_64-pc-windows-msvc")
        .join("bin")
        .join("codex.exe");
    search.path_dirs.iter().find_map(|dir| {
        if !dir.join("codex.cmd").is_file() {
            return None;
        }
        let nested = dir
            .join("node_modules")
            .join("@openai")
            .join("codex")
            .join("node_modules")
            .join(&vendor);
        let hoisted = dir.join("node_modules").join(&vendor);
        [nested, hoisted]
            .into_iter()
            .find(|candidate| candidate.is_file())
    })
}

fn dedupe(dirs: Vec<PathBuf>) -> Vec<PathBuf> {
    let mut seen: Vec<PathBuf> = Vec::new();
    for dir in dirs {
        if !seen.contains(&dir) {
            seen.push(dir);
        }
    }
    seen
}
