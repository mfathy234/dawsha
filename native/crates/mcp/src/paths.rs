//! Path selection, snapshots, and safe config file operations.

use std::fs::{self, OpenOptions};
use std::io::Write;
use std::path::{Path, PathBuf};
use std::time::SystemTime;
/// A server definition accepted by the add and replace operations. Its `Debug` hides environment and
/// header values, which often hold tokens.
#[derive(Clone, PartialEq, Eq)]
pub struct ServerDraft {
    /// Server name within its agent and config scope.
    pub name: String,
    /// Transport kind, currently `stdio`, `http`, or `sse`.
    pub transport: String,
    /// Program to run for stdio servers.
    pub command: String,
    /// Program arguments for stdio servers.
    pub args: Vec<String>,
    /// Environment variables.
    pub env: Vec<(String, String)>,
    /// Endpoint for HTTP or SSE servers.
    pub url: String,
    /// HTTP request headers.
    pub headers: Vec<(String, String)>,
}

impl ServerDraft {
    /// Creates a stdio server draft.
    pub fn stdio(name: impl Into<String>, command: impl Into<String>, args: Vec<String>) -> Self {
        Self {
            name: name.into(),
            transport: "stdio".into(),
            command: command.into(),
            args,
            env: Vec::new(),
            url: String::new(),
            headers: Vec::new(),
        }
    }

    /// Checks draft fields using the MCP form's name, size, and transport rules.
    pub fn validate(&self, agents: &[String]) -> Result<(), String> {
        let name = self.name.as_str();
        let valid_name = !name.is_empty()
            && name.chars().count() <= 64
            && name.chars().next().is_some_and(char::is_alphanumeric)
            && name
                .chars()
                .all(|c| c.is_alphanumeric() || " _.-".contains(c));
        if !valid_name || ["__proto__", "constructor", "prototype"].contains(&name) {
            return Err("Enter a valid server name.".into());
        }
        if agents.is_empty() {
            return Err("Choose at least one agent.".into());
        }
        if agents.iter().any(|a| a == "codex")
            && (!name
                .chars()
                .all(|c| c.is_ascii_alphanumeric() || c == '_' || c == '-')
                || self.transport == "sse")
        {
            return Err("Codex names use letters, digits, dashes and underscores, and Codex does not support SSE.".into());
        }
        if self.transport == "stdio" {
            if self.command.trim().is_empty()
                || self.command.len() > 1000
                || crate::core::has_line_break(&self.command)
            {
                return Err("Enter a valid command.".into());
            }
            if self.args.len() > 100
                || self
                    .args
                    .iter()
                    .any(|arg| arg.len() > 2000 || crate::core::has_line_break(arg))
            {
                return Err("There are too many arguments, or one is too long.".into());
            }
            crate::core::validate_pairs(&self.env, false)?;
        } else if self.transport == "http" || self.transport == "sse" {
            if !crate::core::valid_url(&self.url) {
                return Err("Enter a full address that starts with http:// or https://.".into());
            }
            crate::core::validate_pairs(&self.headers, true)?;
        } else {
            return Err("Choose a supported server transport.".into());
        }
        Ok(())
    }
}

/// A listed server with its source and enabled state.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Server {
    /// Stable identifier scoped to the source file.
    pub id: String,
    /// Agent identifier (`claude` or `codex`).
    pub agent: String,
    /// Config scope label.
    pub scope: String,
    /// Server name.
    pub name: String,
    /// Config file containing the server.
    pub file: PathBuf,
    /// Whether the server is enabled.
    pub enabled: bool,
    /// Whether Dawsha can change enabled state.
    pub toggle: bool,
}

/// A server health row parsed from Claude's CLI output.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Status {
    /// Server name as printed by Claude Code.
    pub name: String,
    /// Health value: `connected`, `failed`, or `auth`.
    pub health: String,
    /// Explanation printed after the status mark, if any.
    pub reason: Option<String>,
}

/// File contents and metadata captured before an edit.
#[derive(Clone, Debug)]
pub struct Snapshot {
    pub(super) text: String,
    modified: Option<SystemTime>,
    size: u64,
}

impl Snapshot {
    /// Returns the text captured from the file.
    pub fn text(&self) -> &str {
        &self.text
    }
}

/// Config folders used by the MCP manager. Every path is supplied by the caller.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct McpPaths {
    /// Claude's user config file.
    pub claude_json: PathBuf,
    /// Codex's config file.
    pub codex_toml: PathBuf,
}

/// Builds config paths from explicit environment values and a supplied home folder.
pub fn mcp_paths(home: &Path, claude_home: Option<&Path>, codex_home: Option<&Path>) -> McpPaths {
    let claude_root = claude_home.unwrap_or(home);
    let codex_root = codex_home
        .map(Path::to_path_buf)
        .unwrap_or_else(|| home.join(".codex"));
    McpPaths {
        claude_json: claude_root.join(".claude.json"),
        codex_toml: codex_root.join("config.toml"),
    }
}

/// Reads a file up to Electron's 20 MiB config limit.
pub fn read_snapshot(path: &Path) -> Result<Snapshot, String> {
    let metadata = fs::metadata(path).map_err(|_| "The file could not be read.".to_string())?;
    if !metadata.is_file() || metadata.len() > 20 * 1024 * 1024 {
        return Err("The file could not be read.".into());
    }
    let text = fs::read_to_string(path).map_err(|_| "The file could not be read.".to_string())?;
    Ok(Snapshot {
        text,
        modified: metadata.modified().ok(),
        size: metadata.len(),
    })
}

/// Reads config text, returning `None` for missing or unreadable files.
pub fn read_text(path: &Path) -> Option<String> {
    read_snapshot(path).ok().map(|snapshot| snapshot.text)
}

/// Checks whether a path is a regular file.
pub fn file_exists(path: &Path) -> bool {
    fs::metadata(path).is_ok_and(|metadata| metadata.is_file())
}

/// Creates a new config file and its parent folders without replacing an existing file.
pub fn create_file(path: &Path, text: &str) -> Result<(), String> {
    if let Some(parent) = path.parent() {
        fs::create_dir_all(parent)
            .map_err(|_| "The file could not be created. Nothing was changed.".to_string())?;
    }
    OpenOptions::new()
        .write(true)
        .create_new(true)
        .open(path)
        .and_then(|mut file| file.write_all(text.as_bytes()))
        .map_err(|_| "The file could not be created. Nothing was changed.".to_string())
}

/// Reports whether an existing file or its nearest existing parent is writable.
pub fn can_write(path: &Path) -> bool {
    if file_exists(path) {
        return OpenOptions::new().append(true).open(path).is_ok();
    }
    path.ancestors()
        .find(|candidate| candidate.is_dir())
        .and_then(|parent| parent.metadata().ok())
        // Windows never opens a folder for writing, so only a folder marked read-only is refused.
        .is_some_and(|parent| cfg!(windows) || !parent.permissions().readonly())
}

/// Saves beside the target, preserving a backup and refusing a stale snapshot.
pub fn save_atomically(path: &Path, text: &str, before: &Snapshot) -> Result<(), String> {
    let metadata = fs::metadata(path)
        .map_err(|_| "The file could not be saved. Nothing was changed.".to_string())?;
    if metadata.len() != before.size || metadata.modified().ok() != before.modified {
        return Err(
            "The file changed while Dawsha was saving. Nothing was written; try again.".into(),
        );
    }
    let temp = sibling_suffix(path, ".dawsha-tmp");
    let backup = sibling_suffix(path, ".dawsha-bak");
    let mode = metadata.permissions();
    let result = (|| -> std::io::Result<()> {
        let mut file = OpenOptions::new()
            .write(true)
            .create_new(true)
            .open(&temp)?;
        file.write_all(text.as_bytes())?;
        file.sync_all()?;
        fs::set_permissions(&temp, mode)?;
        fs::copy(path, &backup)?;
        fs::rename(&temp, path)?;
        Ok(())
    })();
    if result.is_err() {
        let _ = fs::remove_file(&temp);
        return Err("The file could not be saved. Nothing was changed.".into());
    }
    Ok(())
}

/// Lists Claude user, known project, shared project file, and Codex servers.
fn sibling_suffix(path: &Path, suffix: &str) -> PathBuf {
    let mut value = path.as_os_str().to_os_string();
    value.push(suffix);
    PathBuf::from(value)
}
pub(super) fn normal_path(path: &Path) -> String {
    path.to_string_lossy()
        .replace('\\', "/")
        .trim_end_matches('/')
        .to_lowercase()
}

impl std::fmt::Debug for ServerDraft {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        let keys = |pairs: &[(String, String)]| -> Vec<String> {
            pairs.iter().map(|(key, _)| format!("{key}=••••")).collect()
        };
        f.debug_struct("ServerDraft")
            .field("name", &self.name)
            .field("transport", &self.transport)
            .field("command", &self.command)
            .field("args", &self.args)
            .field("env", &keys(&self.env))
            .field("url", &self.url)
            .field("headers", &keys(&self.headers))
            .finish()
    }
}
