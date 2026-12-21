//! Reads and edits Claude and Codex MCP configuration files safely.

use serde_json::{Map, Value};
use std::fs::{self, OpenOptions};
use std::io::Write;
use std::path::{Path, PathBuf};
use std::time::SystemTime;
use toml_edit::{value, DocumentMut, Item, Table};

/// A server definition accepted by the add and replace operations.
#[derive(Clone, Debug, PartialEq, Eq)]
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
                || has_line_break(&self.command)
            {
                return Err("Enter a valid command.".into());
            }
            if self.args.len() > 100
                || self
                    .args
                    .iter()
                    .any(|arg| arg.len() > 2000 || has_line_break(arg))
            {
                return Err("There are too many arguments, or one is too long.".into());
            }
            validate_pairs(&self.env, false)?;
        } else if self.transport == "http" || self.transport == "sse" {
            if !valid_url(&self.url) {
                return Err("Enter a full address that starts with http:// or https://.".into());
            }
            validate_pairs(&self.headers, true)?;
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
    text: String,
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
        .is_some_and(|parent| OpenOptions::new().write(true).open(parent).is_ok())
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
pub fn list_servers(
    claude_file: &Path,
    projects: &[(String, PathBuf)],
    codex_file: &Path,
) -> Result<Vec<Server>, String> {
    let mut out = Vec::new();
    if let Some(text) = read_text(claude_file) {
        list_claude(&text, claude_file, projects, &mut out);
    }
    for (name, folder) in projects {
        if let Some(text) = read_text(&folder.join(".mcp.json")) {
            list_json_map(
                &text,
                "mcpServers",
                &format!("claude:mcpjson:{}", normal_path(folder)),
                "claude",
                &format!("{name} (.mcp.json)"),
                &folder.join(".mcp.json"),
                false,
                &mut out,
            );
        }
    }
    if let Some(text) = read_text(codex_file) {
        list_codex(&text, codex_file, &mut out);
    }
    Ok(out)
}

/// Adds a server to the selected Claude JSON or Codex TOML config file.
pub fn add_server(
    path: &Path,
    agent: &str,
    scope: &str,
    project_folder: Option<&Path>,
    draft: &ServerDraft,
) -> Result<(), String> {
    draft.validate(&[agent.to_string()])?;
    if agent == "claude" {
        let before = read_text(path);
        let mut root = parse_json_object(before.as_deref())?;
        let map = json_map_mut(&mut root, scope, project_folder)?;
        if map.contains_key(&draft.name) {
            return Err(format!("{} is already in this file.", draft.name));
        }
        map.insert(draft.name.clone(), json_entry(draft));
        let text = format_json(&root, before.as_deref());
        write_edit(path, before, &text)
    } else if agent == "codex" {
        let before = read_text(path);
        let mut doc = parse_toml(before.as_deref())?;
        let table = doc
            .as_table_mut()
            .entry("mcp_servers")
            .or_insert(Item::Table(Table::new()))
            .as_table_mut()
            .ok_or_else(|| "The Codex server table could not be edited.".to_string())?;
        if table.contains_key(&draft.name) {
            return Err(format!("{} is already in this file.", draft.name));
        }
        table.insert(&draft.name, toml_entry(draft));
        write_edit(path, before, &doc.to_string())
    } else {
        Err("That agent's MCP config is managed by its own command.".into())
    }
}

/// Removes a named server from the selected scope, preserving unrelated config values.
pub fn remove_server(
    path: &Path,
    agent: &str,
    scope: &str,
    project_folder: Option<&Path>,
    name: &str,
) -> Result<(), String> {
    edit_server(path, agent, scope, project_folder, name, None, None)
}

/// Replaces a named server definition and keeps unmanaged entry values.
pub fn replace_server(
    path: &Path,
    agent: &str,
    scope: &str,
    project_folder: Option<&Path>,
    from: &str,
    draft: &ServerDraft,
) -> Result<(), String> {
    draft.validate(&[agent.to_string()])?;
    edit_server(
        path,
        agent,
        scope,
        project_folder,
        from,
        Some(draft),
        Some(&draft.name),
    )
}

/// Changes the enabled state of one server in a supported config file.
pub fn set_enabled(
    path: &Path,
    agent: &str,
    scope: &str,
    project_folder: Option<&Path>,
    name: &str,
    enabled: bool,
) -> Result<(), String> {
    if agent == "codex" {
        let before = read_snapshot(path)?;
        let mut doc = before
            .text
            .parse::<DocumentMut>()
            .map_err(|_| "The Codex config could not be read.".to_string())?;
        let item = doc
            .get_mut("mcp_servers")
            .and_then(Item::as_table_like_mut)
            .and_then(|map| map.get_mut(name))
            .ok_or_else(|| "That server is no longer in the file.".to_string())?;
        if let Some(table) = item.as_table_like_mut() {
            table.insert("enabled", value(enabled));
        } else {
            return Err("Dawsha cannot switch this server. Edit the file instead.".into());
        }
        return save_atomically(path, &doc.to_string(), &before);
    }
    if agent != "claude" || scope != "project" {
        return Err("Dawsha cannot switch this server. Edit the file instead.".into());
    }
    let before = read_snapshot(path)?;
    let mut root = parse_json_object(Some(&before.text))?;
    let projects = root
        .get_mut("projects")
        .and_then(Value::as_object_mut)
        .ok_or_else(|| "That server is no longer in the file.".to_string())?;
    let key = projects
        .keys()
        .find(|key| {
            project_folder.is_some_and(|folder| normal_path(Path::new(key)) == normal_path(folder))
        })
        .cloned()
        .ok_or_else(|| "That server is no longer in the file.".to_string())?;
    let project = projects
        .get_mut(&key)
        .and_then(Value::as_object_mut)
        .ok_or_else(|| "That server is no longer in the file.".to_string())?;
    if !project
        .get("mcpServers")
        .and_then(Value::as_object)
        .is_some_and(|servers| servers.contains_key(name))
    {
        return Err("That server is no longer in the file.".into());
    }
    let disabled = project
        .entry("disabledMcpServers")
        .or_insert_with(|| Value::Array(Vec::new()))
        .as_array_mut()
        .ok_or_else(|| "The project config could not be edited.".to_string())?;
    disabled.retain(|item| item.as_str() != Some(name));
    if !enabled {
        disabled.push(Value::String(name.to_string()));
    }
    if disabled.is_empty() {
        project.remove("disabledMcpServers");
    }
    save_atomically(path, &format_json(&root, Some(&before.text)), &before)
}

/// Parses Claude's `mcp list` output into server status rows.
pub fn parse_status(output: &str) -> Vec<Status> {
    output
        .lines()
        .filter_map(|line| {
            let (name, tail) = line.trim().split_once(": ")?;
            let (_, status) = tail.rsplit_once(" - ")?;
            let mut chars = status.chars();
            let mark = chars.next()?;
            if !matches!(mark, '✓' | '✗' | '✘' | '⚠' | '!') {
                return None;
            }
            let reason = chars.as_str().trim();
            let health = if mark == '✓' {
                "connected"
            } else if mark == '⚠' || reason.to_lowercase().contains("auth") {
                "auth"
            } else {
                "failed"
            };
            Some(Status {
                name: name.to_string(),
                health: health.into(),
                reason: if health == "connected" || reason.is_empty() {
                    None
                } else {
                    Some(reason.to_string())
                },
            })
        })
        .collect()
}

/// Checks whether Claude recorded trust for a project folder.
pub fn folder_trusted(claude_json_text: Option<&str>, folder: &Path) -> bool {
    let Some(text) = claude_json_text else {
        return false;
    };
    let Ok(root) = serde_json::from_str::<Value>(text) else {
        return false;
    };
    let Some(projects) = root.get("projects").and_then(Value::as_object) else {
        return false;
    };
    let wanted = normal_path(folder);
    projects.iter().any(|(path, value)| {
        normal_path(Path::new(path)) == wanted
            && value.get("hasTrustDialogAccepted").and_then(Value::as_bool) == Some(true)
    })
}

/// A status row associated with a listed Claude server.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct StatusById {
    /// Server id from the config listing.
    pub id: String,
    /// Health returned by Claude Code.
    pub health: String,
    /// Optional explanation from Claude Code.
    pub reason: Option<String>,
}

/// Maps home and project status runs to the Claude servers visible in each run.
pub fn status_by_id(
    servers: &[Server],
    runs: &[(Option<PathBuf>, Vec<Status>)],
) -> Vec<StatusById> {
    let mut result = Vec::new();
    for server in servers.iter().filter(|server| server.agent == "claude") {
        let matching = runs.iter().find_map(|(folder, statuses)| {
            let visible = if server.id.starts_with("claude:user:") {
                folder.is_none()
            } else {
                folder.as_ref().is_some_and(|path| {
                    let prefix = if server.id.starts_with("claude:mcpjson:") {
                        "claude:mcpjson:"
                    } else {
                        "claude:local:"
                    };
                    server
                        .id
                        .starts_with(&format!("{prefix}{}:", normal_path(path)))
                })
            };
            visible
                .then(|| statuses.iter().find(|status| status.name == server.name))
                .flatten()
        });
        if let Some(status) = matching {
            result.push(StatusById {
                id: server.id.clone(),
                health: status.health.clone(),
                reason: status.reason.clone(),
            });
        }
    }
    result
}

fn has_line_break(value: &str) -> bool {
    value.chars().any(|c| c == '\r' || c == '\n' || c == '\0')
}
fn valid_url(url: &str) -> bool {
    (url.starts_with("http://") || url.starts_with("https://"))
        && url
            .split("//")
            .nth(1)
            .is_some_and(|host| !host.split('/').next().unwrap_or_default().is_empty())
        && url.len() <= 2000
        && !has_line_break(url)
}
fn validate_pairs(pairs: &[(String, String)], headers: bool) -> Result<(), String> {
    if pairs.len() > 100 {
        return Err("There are too many entries.".into());
    }
    let mut keys = Vec::new();
    for (key, value) in pairs {
        let valid = if headers {
            !key.is_empty()
                && key
                    .chars()
                    .all(|c| c.is_ascii_alphanumeric() || "!#$%&'*+-.^_`|~".contains(c))
        } else {
            !key.is_empty()
                && key
                    .chars()
                    .next()
                    .is_some_and(|c| c.is_ascii_alphabetic() || c == '_')
                && key.chars().all(|c| c.is_ascii_alphanumeric() || c == '_')
        };
        if !valid || key.len() > 200 || value.len() > 4000 || has_line_break(value) {
            return Err("Enter valid variable or header names and values.".into());
        }
        if keys
            .iter()
            .any(|seen: &String| seen.eq_ignore_ascii_case(key))
        {
            return Err("Names must be different.".into());
        }
        keys.push(key.clone());
    }
    Ok(())
}

fn sibling_suffix(path: &Path, suffix: &str) -> PathBuf {
    let mut value = path.as_os_str().to_os_string();
    value.push(suffix);
    PathBuf::from(value)
}
fn normal_path(path: &Path) -> String {
    path.to_string_lossy()
        .replace('\\', "/")
        .trim_end_matches('/')
        .to_lowercase()
}
fn write_edit(path: &Path, before: Option<String>, text: &str) -> Result<(), String> {
    if let Some(old) = before {
        let snapshot = read_snapshot(path)?;
        if snapshot.text != old {
            return Err(
                "The file changed while Dawsha was saving. Nothing was written; try again.".into(),
            );
        }
        save_atomically(path, text, &snapshot)
    } else {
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
}
fn parse_json_object(text: Option<&str>) -> Result<Value, String> {
    match text { None | Some("") => Ok(Value::Object(Map::new())), Some(text) => serde_json::from_str::<Value>(text).map_err(|_| "Dawsha could not read this file as plain JSON. Nothing was changed; edit it by hand.".into()).and_then(|value| if value.is_object() { Ok(value) } else { Err("Dawsha could not read this file as plain JSON. Nothing was changed; edit it by hand.".into()) }) }
}
fn indent(text: Option<&str>) -> usize {
    text.and_then(|s| {
        s.lines().find_map(|line| {
            let n = line.chars().take_while(|c| *c == ' ' || *c == '\t').count();
            if n > 0 && line.trim_start().starts_with('"') {
                Some(n)
            } else {
                None
            }
        })
    })
    .unwrap_or(2)
}
fn format_json(value: &Value, original: Option<&str>) -> String {
    let mut text = serde_json::to_string_pretty(value).unwrap_or_else(|_| "{}".into());
    let wanted = indent(original);
    if wanted != 2 {
        let spaces = " ".repeat(wanted);
        text = text
            .lines()
            .map(|line| {
                let count = line.chars().take_while(|c| *c == ' ').count();
                format!(
                    "{}{}",
                    spaces.repeat(count / 2),
                    line.trim_start_matches(' ')
                )
            })
            .collect::<Vec<_>>()
            .join("\n");
    }
    if original.is_none_or(|s| s.ends_with('\n') || s.trim().is_empty()) {
        text.push('\n');
    }
    text
}
fn json_entry(draft: &ServerDraft) -> Value {
    let mut entry = Map::new();
    if draft.transport == "stdio" {
        entry.insert("type".into(), Value::String("stdio".into()));
        entry.insert("command".into(), Value::String(draft.command.trim().into()));
        entry.insert(
            "args".into(),
            Value::Array(draft.args.iter().cloned().map(Value::String).collect()),
        );
        entry.insert("env".into(), pairs_value(&draft.env));
    } else {
        entry.insert("type".into(), Value::String(draft.transport.clone()));
        entry.insert("url".into(), Value::String(draft.url.trim().into()));
        if !draft.headers.is_empty() {
            entry.insert("headers".into(), pairs_value(&draft.headers));
        }
    }
    Value::Object(entry)
}
fn pairs_value(pairs: &[(String, String)]) -> Value {
    Value::Object(
        pairs
            .iter()
            .map(|(key, value)| (key.clone(), Value::String(value.clone())))
            .collect(),
    )
}
fn json_map_mut<'a>(
    root: &'a mut Value,
    scope: &str,
    folder: Option<&Path>,
) -> Result<&'a mut Map<String, Value>, String> {
    if scope == "user" {
        return root
            .as_object_mut()
            .ok_or_else(|| "The config could not be edited.".to_string())?
            .entry("mcpServers")
            .or_insert_with(|| Value::Object(Map::new()))
            .as_object_mut()
            .ok_or_else(|| "The config could not be edited.".to_string());
    }
    let folder = folder.ok_or_else(|| "Choose a project.".to_string())?;
    let projects = root
        .as_object_mut()
        .ok_or_else(|| "The config could not be edited.".to_string())?
        .entry("projects")
        .or_insert_with(|| Value::Object(Map::new()))
        .as_object_mut()
        .ok_or_else(|| "The config could not be edited.".to_string())?;
    let key = projects
        .keys()
        .find(|key| normal_path(Path::new(key)) == normal_path(folder))
        .cloned()
        .unwrap_or_else(|| folder.to_string_lossy().replace('\\', "/"));
    let project = projects
        .entry(key)
        .or_insert_with(|| Value::Object(Map::new()))
        .as_object_mut()
        .ok_or_else(|| "The project config could not be edited.".to_string())?;
    project
        .entry("mcpServers")
        .or_insert_with(|| Value::Object(Map::new()))
        .as_object_mut()
        .ok_or_else(|| "The project config could not be edited.".to_string())
}
fn parse_toml(text: Option<&str>) -> Result<DocumentMut, String> {
    text.unwrap_or_default()
        .parse::<DocumentMut>()
        .map_err(|_| "The Codex config could not be read.".into())
}
fn toml_entry(draft: &ServerDraft) -> Item {
    let mut table = Table::new();
    if draft.transport == "stdio" {
        table.insert("command", value(draft.command.trim()));
        let mut args = toml_edit::Array::new();
        for arg in &draft.args {
            args.push(arg.as_str());
        }
        table.insert("args", value(args));
        if !draft.env.is_empty() {
            let mut env = Table::new();
            for (key, val) in &draft.env {
                env.insert(key, value(val));
            }
            table.insert("env", Item::Table(env));
        }
    } else {
        table.insert("url", value(draft.url.trim()));
        if !draft.headers.is_empty() {
            let mut headers = Table::new();
            for (key, val) in &draft.headers {
                headers.insert(key, value(val));
            }
            table.insert("http_headers", Item::Table(headers));
        }
    }
    Item::Table(table)
}
fn list_claude(text: &str, file: &Path, projects: &[(String, PathBuf)], out: &mut Vec<Server>) {
    if let Ok(root) = serde_json::from_str::<Value>(text) {
        list_map_value(
            &root,
            "mcpServers",
            "claude:user",
            "claude",
            "User",
            file,
            false,
            out,
        );
        for (name, folder) in projects {
            if let Some(project) = root
                .get("projects")
                .and_then(Value::as_object)
                .and_then(|map| {
                    map.iter()
                        .find(|(key, _)| normal_path(Path::new(key)) == normal_path(folder))
                        .map(|(_, value)| value)
                })
            {
                list_value(
                    project,
                    "mcpServers",
                    &format!("claude:local:{}", normal_path(folder)),
                    "claude",
                    name,
                    file,
                    true,
                    out,
                );
            }
        }
    }
}
#[allow(clippy::too_many_arguments)]
fn list_map_value(
    root: &Value,
    key: &str,
    prefix: &str,
    agent: &str,
    scope: &str,
    file: &Path,
    toggle: bool,
    out: &mut Vec<Server>,
) {
    if let Some(map) = root.get(key).and_then(Value::as_object) {
        for (name, value) in map {
            out.push(Server {
                id: format!("{prefix}:{name}"),
                agent: agent.into(),
                scope: scope.into(),
                name: name.clone(),
                file: file.into(),
                enabled: value.get("enabled").and_then(Value::as_bool) != Some(false),
                toggle,
            });
        }
    }
}
#[allow(clippy::too_many_arguments)]
fn list_value(
    root: &Value,
    key: &str,
    prefix: &str,
    agent: &str,
    scope: &str,
    file: &Path,
    toggle: bool,
    out: &mut Vec<Server>,
) {
    list_map_value(root, key, prefix, agent, scope, file, toggle, out);
}
#[allow(clippy::too_many_arguments)]
fn list_json_map(
    text: &str,
    key: &str,
    prefix: &str,
    agent: &str,
    scope: &str,
    file: &Path,
    toggle: bool,
    out: &mut Vec<Server>,
) {
    if let Ok(root) = serde_json::from_str::<Value>(text) {
        list_map_value(&root, key, prefix, agent, scope, file, toggle, out);
    }
}
fn list_codex(text: &str, file: &Path, out: &mut Vec<Server>) {
    if let Ok(doc) = text.parse::<DocumentMut>() {
        if let Some(map) = doc.get("mcp_servers").and_then(Item::as_table_like) {
            for (name, item) in map.iter() {
                out.push(Server {
                    id: format!("codex:user:{name}"),
                    agent: "codex".into(),
                    scope: "User".into(),
                    name: name.into(),
                    file: file.into(),
                    enabled: item.get("enabled").and_then(Item::as_bool) != Some(false),
                    toggle: true,
                });
            }
        }
    }
}
fn edit_server(
    path: &Path,
    agent: &str,
    scope: &str,
    folder: Option<&Path>,
    name: &str,
    draft: Option<&ServerDraft>,
    new_name: Option<&str>,
) -> Result<(), String> {
    let before = read_text(path).ok_or_else(|| "The file could not be read.".to_string())?;
    if agent == "claude" {
        let mut root = parse_json_object(Some(&before))?;
        let map = json_map_mut(&mut root, scope, folder)?;
        let old = map
            .remove(name)
            .ok_or_else(|| "That server is no longer in the file.".to_string())?;
        if let Some(draft) = draft {
            if new_name != Some(name) && map.contains_key(&draft.name) {
                map.insert(name.into(), old);
                return Err(format!("{} is already in this file.", draft.name));
            }
            let mut entry = json_entry(draft);
            if let (Some(new), Some(previous)) = (entry.as_object_mut(), old.as_object()) {
                for (key, value) in previous {
                    if ![
                        "type", "command", "args", "env", "url", "httpUrl", "headers",
                    ]
                    .contains(&key.as_str())
                    {
                        new.insert(key.clone(), value.clone());
                    }
                }
            }
            map.insert(draft.name.clone(), entry);
        }
        write_edit(
            path,
            Some(before.clone()),
            &format_json(&root, Some(&before)),
        )
    } else if agent == "codex" {
        let mut doc = parse_toml(Some(&before))?;
        let map = doc
            .get_mut("mcp_servers")
            .and_then(Item::as_table_like_mut)
            .ok_or_else(|| "That server is no longer in the file.".to_string())?;
        let old = map
            .remove(name)
            .ok_or_else(|| "That server is no longer in the file.".to_string())?;
        if let Some(draft) = draft {
            if new_name != Some(name) && map.contains_key(&draft.name) {
                map.insert(name, old);
                return Err(format!("{} is already in this file.", draft.name));
            }
            let mut entry = toml_entry(draft);
            if let (Some(new), Some(previous)) = (entry.as_table_mut(), old.as_table()) {
                for (key, value) in previous.iter() {
                    if !["command", "args", "env", "url", "http_headers"].contains(&key) {
                        new.insert(key, value.clone());
                    }
                }
            }
            map.insert(&draft.name, entry);
        }
        write_edit(path, Some(before), &doc.to_string())
    } else {
        Err("That agent's MCP config is managed by its own command.".into())
    }
}
