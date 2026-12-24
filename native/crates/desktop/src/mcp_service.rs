//! The work behind the MCP tab: listing the servers of Claude Code and Codex, the live status from `claude mcp list`, and every
//! change to their config files. Each call takes the paths it needs, so the window can run it on a background task.

use crate::services::now_millis;
use dawsha_mcp::{
    add_server, can_write, folder_key, folder_trusted, list_servers, read_server, read_text,
    remove_server, replace_server, set_enabled, McpPaths, McpStatusReport, Server, ServerDraft,
    StatusCache, StatusCommandRunner, StatusProject, StatusRefreshOptions,
};
use std::io::Read;
use std::path::{Path, PathBuf};
use std::process::{Command, Stdio};
use std::time::{Duration, Instant};

/// The sentence shown when the home folder cannot be found.
const NO_HOME: &str = "Could not find your home folder.";
/// The sentence shown when a switch is not possible in the file.
const NO_SWITCH: &str = "Dawsha cannot switch this server. Edit the file instead.";
/// The mask shown in place of secret values.
pub const MASK: &str = "••••••••";

/// Where the MCP config files are, and the home folder that Claude Code's own status command runs in.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct McpLocations {
    /// Claude Code's user file and Codex's config file.
    pub paths: McpPaths,
    /// The home folder, where Claude Code's user-level status check runs.
    pub home: PathBuf,
}

/// The project folders the MCP tab reads: each recent folder with the name it is listed under.
pub type Projects = Vec<(String, PathBuf)>;

/// One listed server with the command line it runs, masked.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct McpRow {
    /// The server as the agent's file lists it.
    pub server: Server,
    /// The transport: `stdio`, `http` or `sse`.
    pub transport: String,
    /// The command or URL, with secret arguments masked.
    pub line: String,
    /// The environment variables and headers by name; true marks a header. Values stay in the file.
    pub entries: Vec<(bool, String)>,
}

/// What the tab shows after a read or a change: every server and whether each agent's file can be written.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct McpSnapshot {
    /// Every server of every agent, in the files' order.
    pub rows: Vec<McpRow>,
    /// Whether Dawsha can write Claude Code's file right now.
    pub claude_writable: bool,
    /// Whether Dawsha can write Codex's file right now.
    pub codex_writable: bool,
}

/// A new server from the form: the fields, the agents it is added to, and where it goes.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct NewServer {
    /// The validated definition.
    pub draft: ServerDraft,
    /// `claude`, `codex`, or both.
    pub agents: Vec<String>,
    /// `user`, `project` or `shared`.
    pub scope: String,
    /// The project a project or shared scope belongs to.
    pub project: Option<(String, PathBuf)>,
}

/// Where one listed server lives: the file, the agent, the scope and the project folder that scope needs.
struct Target {
    path: PathBuf,
    agent: String,
    scope: String,
    folder: Option<PathBuf>,
}

/// The id prefix every server in one file and scope carries.
fn prefix_of(agent: &str, scope: &str, folder: Option<&Path>) -> String {
    match (agent, scope, folder) {
        ("codex", _, _) => "codex:user:".into(),
        ("claude", "project", Some(folder)) => format!("claude:local:{}:", folder_key(folder)),
        ("claude", "shared", Some(folder)) => format!("claude:mcpjson:{}:", folder_key(folder)),
        _ => "claude:user:".into(),
    }
}

fn target_of(server: &Server, paths: &McpPaths, projects: &Projects) -> Option<Target> {
    if server.agent == "codex" {
        return Some(Target {
            path: paths.codex_toml.clone(),
            agent: "codex".into(),
            scope: "user".into(),
            folder: None,
        });
    }
    if server.id.starts_with("claude:user:") {
        return Some(Target {
            path: paths.claude_json.clone(),
            agent: "claude".into(),
            scope: "user".into(),
            folder: None,
        });
    }
    for (_, folder) in projects {
        if server
            .id
            .starts_with(&prefix_of("claude", "project", Some(folder)))
        {
            return Some(Target {
                path: paths.claude_json.clone(),
                agent: "claude".into(),
                scope: "project".into(),
                folder: Some(folder.clone()),
            });
        }
        if server
            .id
            .starts_with(&prefix_of("claude", "shared", Some(folder)))
        {
            return Some(Target {
                path: folder.join(".mcp.json"),
                agent: "claude".into(),
                scope: "user".into(),
                folder: None,
            });
        }
    }
    None
}

fn find<'a>(rows: &'a [McpRow], id: &str) -> Result<&'a McpRow, String> {
    rows.iter()
        .find(|row| row.server.id == id)
        .ok_or_else(|| "That server is no longer listed.".to_string())
}

fn missing_home(locations: Option<&McpLocations>) -> Result<&McpLocations, String> {
    locations.ok_or_else(|| NO_HOME.to_string())
}

/// Lists every server, with the command line each one runs.
pub fn load_mcp(
    locations: Option<&McpLocations>,
    projects: &Projects,
) -> Result<McpSnapshot, String> {
    let loc = missing_home(locations)?;
    let paths = &loc.paths;
    let servers = list_servers(&paths.claude_json, projects, &paths.codex_toml)?;
    let rows = servers
        .into_iter()
        .map(|server| {
            let (transport, line, entries) =
                command_line(&server, paths, projects).unwrap_or_default();
            McpRow {
                server,
                transport,
                line,
                entries,
            }
        })
        .collect();
    Ok(McpSnapshot {
        rows,
        claude_writable: can_write(&paths.claude_json),
        codex_writable: can_write(&paths.codex_toml),
    })
}

/// Two texts of a server and the names of its values, each with whether it is a header.
type Listed = (String, String, Vec<(bool, String)>);

fn command_line(server: &Server, paths: &McpPaths, projects: &Projects) -> Option<Listed> {
    let target = target_of(server, paths, projects)?;
    let draft = read_server(
        &target.path,
        &target.agent,
        &target.scope,
        target.folder.as_deref(),
        &server.name,
    )
    .ok()?;
    let entries = draft
        .env
        .iter()
        .map(|(key, _)| (false, key.clone()))
        .chain(draft.headers.iter().map(|(key, _)| (true, key.clone())))
        .collect();
    Some((draft.transport.clone(), masked_line(&draft), entries))
}

/// The command and its arguments, or the URL; arguments that carry a secret are masked.
pub fn masked_line(draft: &ServerDraft) -> String {
    if draft.transport == "stdio" {
        let mut parts = vec![draft.command.clone()];
        let mut hide_next = false;
        for arg in &draft.args {
            if hide_next {
                parts.push(MASK.into());
                hide_next = false;
            } else if let Some((flag, _)) = arg.split_once('=') {
                if is_secret_name(flag.trim_start_matches('-')) {
                    parts.push(format!("{flag}={MASK}"));
                    continue;
                }
                parts.push(arg.clone());
            } else {
                hide_next = is_secret_name(arg.trim_start_matches('-')) && arg.starts_with('-');
                parts.push(arg.clone());
            }
        }
        parts.join(" ")
    } else {
        masked_url(&draft.url)
    }
}

/// The URL with the values of secret query parameters masked.
fn masked_url(url: &str) -> String {
    let Some((base, query)) = url.split_once('?') else {
        return url.to_string();
    };
    let query: Vec<String> = query
        .split('&')
        .map(|pair| match pair.split_once('=') {
            Some((key, _)) if is_secret_name(key) || key.eq_ignore_ascii_case("key") => {
                format!("{key}={MASK}")
            }
            _ => pair.to_string(),
        })
        .collect();
    format!("{base}?{}", query.join("&"))
}

/// Whether a key or flag name reads like a credential, such as `token` or `api-key`.
pub fn is_secret_name(name: &str) -> bool {
    let joined: String = name
        .chars()
        .filter(|c| c.is_ascii_alphanumeric())
        .collect::<String>()
        .to_ascii_lowercase();
    [
        "password",
        "passwd",
        "secret",
        "token",
        "apikey",
        "accesskey",
        "privatekey",
        "credential",
        "auth",
    ]
    .iter()
    .any(|word| joined.contains(word))
}

/// The status of every Claude server, from `claude mcp list` run in each folder that is trusted.
pub fn load_status(
    locations: Option<&McpLocations>,
    projects: &Projects,
    servers: &[Server],
) -> McpStatusReport {
    let Some(loc) = locations else {
        return McpStatusReport {
            by_id: Default::default(),
            checked_at: None,
            error: Some(NO_HOME.into()),
        };
    };
    let claude_text = read_text(&loc.paths.claude_json);
    let status_projects: Vec<StatusProject> = projects
        .iter()
        .map(|(name, folder)| StatusProject {
            name: name.clone(),
            folder: folder.clone(),
        })
        .collect();
    StatusCache::new().refresh(
        servers,
        &status_projects,
        StatusRefreshOptions {
            home: &loc.home,
            now: now_millis().max(0) as u64,
            force: true,
        },
        &ClaudeMcpList,
        |folder| folder_trusted(claude_text.as_deref(), folder),
    )
}

/// Runs `claude mcp list` in a folder and returns its output.
struct ClaudeMcpList;

impl StatusCommandRunner for ClaudeMcpList {
    fn run(&self, cwd: &Path) -> Result<String, String> {
        // The same lookup that starts Claude Code for sessions, so Windows installs (npm, the native
        // installer, Volta and the rest) are found; no shell is involved.
        let path = std::env::var_os("PATH").unwrap_or_default();
        let lookup = |name: &str| std::env::var(name).ok();
        let home = std::env::var_os("USERPROFILE").map(PathBuf::from);
        let search = crate::missions_ui::locator::search_from_env(&path, &lookup, home.as_deref());
        let program = crate::missions_ui::locator::locate(
            "claude",
            crate::missions_ui::locator::override_var("claude")
                .and_then(|name| std::env::var(name).ok())
                .as_deref(),
            &search,
        )?;
        let mut command = Command::new(program);
        command.args(["mcp", "list"]).current_dir(cwd);
        list_output(command, LIST_WITHIN)
    }
}

/// Every server is contacted, so this is slow; past it the list counts as unanswered.
const LIST_WITHIN: Duration = Duration::from_secs(60);
const LIST_POLL: Duration = Duration::from_millis(50);
const LIST_MAX: u64 = 1024 * 1024;

/// What the command printed. Something it left running can hold the output open, so nothing waits
/// for the output longer than for the command.
fn list_output(mut command: Command, within: Duration) -> Result<String, String> {
    command
        .stdin(Stdio::null())
        .stdout(Stdio::piped())
        .stderr(Stdio::null());
    #[cfg(windows)]
    {
        use std::os::windows::process::CommandExt;
        const CREATE_NO_WINDOW: u32 = 0x0800_0000;
        command.creation_flags(CREATE_NO_WINDOW);
    }
    let failed = || "Claude Code could not report its servers.".to_string();
    let mut child = command.spawn().map_err(|_| failed())?;
    let stdout = child.stdout.take().ok_or_else(failed)?;
    let (sender, printed) = std::sync::mpsc::channel();
    std::thread::spawn(move || {
        let mut bytes = Vec::new();
        let read = stdout.take(LIST_MAX).read_to_end(&mut bytes);
        let _ = sender.send(read.map(|_| bytes));
    });
    let deadline = Instant::now() + within;
    while matches!(child.try_wait(), Ok(None)) {
        if Instant::now() >= deadline {
            let _ = child.kill();
            let _ = child.wait();
            return Err("Claude Code took too long to report its servers.".to_string());
        }
        std::thread::sleep(LIST_POLL);
    }
    let left = deadline.saturating_duration_since(Instant::now());
    let bytes = printed
        .recv_timeout(left.min(Duration::from_secs(5)))
        .map_err(|_| failed())?
        .map_err(|_| failed())?;
    Ok(String::from_utf8_lossy(&bytes).into_owned())
}

/// Everything the Edit form needs about one server: its definition, and where it lives.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct EditTarget {
    /// The listed server's id.
    pub id: String,
    /// The agent that owns it.
    pub agent: String,
    /// The scope it is listed under: `user`, `project` or `shared`.
    pub scope: String,
    /// The project it belongs to, for a project scope.
    pub project: Option<(String, PathBuf)>,
    /// The definition as the file holds it, values included.
    pub draft: ServerDraft,
}

/// Reads one server's definition for the Edit form.
pub fn read_for_edit(
    locations: Option<&McpLocations>,
    projects: &Projects,
    id: &str,
) -> Result<EditTarget, String> {
    let loc = missing_home(locations)?;
    let server = find(&load_rows(loc, projects)?, id)?.server.clone();
    let target = target_of(&server, &loc.paths, projects)
        .ok_or_else(|| "That server is no longer listed.".to_string())?;
    let draft = read_server(
        &target.path,
        &target.agent,
        &target.scope,
        target.folder.as_deref(),
        &server.name,
    )?;
    let project = projects
        .iter()
        .find(|(_, folder)| target.folder.as_deref() == Some(folder.as_path()))
        .cloned();
    Ok(EditTarget {
        scope: scope_of_id(&server.id).into(),
        id: server.id,
        agent: target.agent,
        project,
        draft,
    })
}

fn load_rows(loc: &McpLocations, projects: &Projects) -> Result<Vec<McpRow>, String> {
    Ok(load_mcp(Some(loc), projects)?.rows)
}

/// Adds the server to each chosen agent's file. Every name is checked before anything is written.
pub fn add_mcp(
    locations: Option<&McpLocations>,
    projects: &Projects,
    new: &NewServer,
) -> Result<McpSnapshot, String> {
    let loc = missing_home(locations)?;
    let rows = load_rows(loc, projects)?;
    let mut targets = Vec::new();
    for agent in &new.agents {
        let scope = if agent == "codex" {
            "user"
        } else {
            new.scope.as_str()
        };
        let folder = new.project.as_ref().map(|(_, folder)| folder.clone());
        let target = scoped_target(agent, scope, folder.as_deref(), &loc.paths)?;
        let prefix = prefix_of(agent, scope, folder.as_deref());
        if rows
            .iter()
            .any(|row| row.server.id.starts_with(&prefix) && row.server.name == new.draft.name)
        {
            return Err(format!(
                "{} already has a server called {} ({}). Pick another name, or edit that one.",
                agent_label(agent),
                new.draft.name,
                scope_label(scope)
            ));
        }
        targets.push(target);
    }
    for target in &targets {
        add_server(
            &target.path,
            &target.agent,
            &target.scope,
            target.folder.as_deref(),
            &new.draft,
        )?;
    }
    load_mcp(Some(loc), projects)
}

fn scoped_target(
    agent: &str,
    scope: &str,
    folder: Option<&Path>,
    paths: &McpPaths,
) -> Result<Target, String> {
    if agent == "codex" {
        return Ok(Target {
            path: paths.codex_toml.clone(),
            agent: agent.into(),
            scope: "user".into(),
            folder: None,
        });
    }
    if scope == "user" {
        return Ok(Target {
            path: paths.claude_json.clone(),
            agent: agent.into(),
            scope: "user".into(),
            folder: None,
        });
    }
    let folder = folder.ok_or_else(|| "Choose a project.".to_string())?;
    match scope {
        "project" => Ok(Target {
            path: paths.claude_json.clone(),
            agent: agent.into(),
            scope: "project".into(),
            folder: Some(folder.to_path_buf()),
        }),
        "shared" => Ok(Target {
            path: folder.join(".mcp.json"),
            agent: agent.into(),
            scope: "user".into(),
            folder: None,
        }),
        _ => Err("Choose a project.".into()),
    }
}

/// Rewrites one listed server from the form. Its agent and scope stay; other values in its entry are kept.
pub fn edit_mcp(
    locations: Option<&McpLocations>,
    projects: &Projects,
    id: &str,
    draft: &ServerDraft,
) -> Result<McpSnapshot, String> {
    let loc = missing_home(locations)?;
    let rows = load_rows(loc, projects)?;
    let row = find(&rows, id)?;
    let target = target_of(&row.server, &loc.paths, projects)
        .ok_or_else(|| "That server is no longer listed.".to_string())?;
    let prefix = row
        .server
        .id
        .strip_suffix(row.server.name.as_str())
        .unwrap_or_default();
    if draft.name != row.server.name
        && rows
            .iter()
            .any(|other| other.server.id.starts_with(prefix) && other.server.name == draft.name)
    {
        return Err(format!(
            "{} already has a server called {}. Pick another name, or edit that one.",
            agent_label(&target.agent),
            draft.name
        ));
    }
    replace_server(
        &target.path,
        &target.agent,
        &target.scope,
        target.folder.as_deref(),
        &row.server.name,
        draft,
    )?;
    load_mcp(Some(loc), projects)
}

/// Switches one listed server on or off in its own file, changing only that entry.
pub fn toggle_mcp(
    locations: Option<&McpLocations>,
    projects: &Projects,
    id: &str,
    enabled: bool,
) -> Result<McpSnapshot, String> {
    let loc = missing_home(locations)?;
    let rows = load_rows(loc, projects)?;
    let row = find(&rows, id)?;
    if !row.server.toggle {
        return Err(NO_SWITCH.into());
    }
    let target =
        target_of(&row.server, &loc.paths, projects).ok_or_else(|| NO_SWITCH.to_string())?;
    set_enabled(
        &target.path,
        &target.agent,
        &target.scope,
        target.folder.as_deref(),
        &row.server.name,
        enabled,
    )?;
    load_mcp(Some(loc), projects)
}

/// Removes one listed server from its own file. Nothing else in the file changes.
pub fn remove_mcp(
    locations: Option<&McpLocations>,
    projects: &Projects,
    id: &str,
) -> Result<McpSnapshot, String> {
    let loc = missing_home(locations)?;
    let rows = load_rows(loc, projects)?;
    let row = find(&rows, id)?;
    let target = target_of(&row.server, &loc.paths, projects)
        .ok_or_else(|| "That server is no longer listed.".to_string())?;
    remove_server(
        &target.path,
        &target.agent,
        &target.scope,
        target.folder.as_deref(),
        &row.server.name,
    )?;
    load_mcp(Some(loc), projects)
}

/// Opens the folder that holds the server's config file in Explorer.
pub fn reveal_mcp(
    locations: Option<&McpLocations>,
    projects: &Projects,
    id: &str,
) -> Result<(), String> {
    let loc = missing_home(locations)?;
    let rows = load_rows(loc, projects)?;
    let row = find(&rows, id)?;
    let file = target_of(&row.server, &loc.paths, projects)
        .map(|target| target.path)
        .ok_or_else(|| "That server is no longer listed.".to_string())?;
    let folder = file.parent().unwrap_or(&file).to_path_buf();
    Command::new("explorer")
        .arg(crate::path_utils::plain_path(&folder))
        .spawn()
        .map(|_| ())
        .map_err(|_| "The folder could not be opened.".to_string())
}

/// Opens the listed server's config file with its default application after checking its real path.
pub fn open_mcp_config_with(
    launcher: &dyn crate::file_actions::ProgramLauncher,
    locations: Option<&McpLocations>,
    projects: &Projects,
    id: &str,
) -> Result<(), String> {
    let loc = missing_home(locations)?;
    let rows = load_rows(loc, projects)?;
    let row = find(&rows, id)?;
    let file = target_of(&row.server, &loc.paths, projects)
        .map(|target| target.path)
        .ok_or_else(|| "That server is no longer listed.".to_string())?;
    let parent = file
        .parent()
        .ok_or_else(|| "The config file could not be opened.".to_string())?
        .canonicalize()
        .map_err(|_| "The config file could not be opened.".to_string())?;
    let full = file
        .canonicalize()
        .map_err(|_| "The config file could not be opened.".to_string())?;
    if !full.starts_with(&parent) || !full.is_file() {
        return Err("The config file could not be opened.".to_string());
    }
    let program = if cfg!(windows) {
        "explorer.exe"
    } else if cfg!(target_os = "macos") {
        "open"
    } else {
        "xdg-open"
    };
    let full = crate::path_utils::plain_path(&full);
    launcher.launch(program, &[full.to_string_lossy().into_owned()])
}

/// The scope a listed server's id says it is in.
pub fn scope_of_id(id: &str) -> &'static str {
    if id.starts_with("claude:local:") {
        "project"
    } else if id.starts_with("claude:mcpjson:") {
        "shared"
    } else {
        "user"
    }
}

fn agent_label(agent: &str) -> &'static str {
    if agent == "codex" {
        "Codex"
    } else {
        "Claude Code"
    }
}

fn scope_label(scope: &str) -> &'static str {
    match scope {
        "project" => "this project",
        "shared" => "Shared .mcp.json",
        _ => "User",
    }
}
