//! Gives a new Claude or Codex pane the `dawsha-missions`, `dawsha-http`, `dawsha-plan`, `dawsha-checks`, `dawsha-notes`, `dawsha-db`, `dawsha-factory` and `dawsha-app` MCP servers. No user-level agent config is touched.

use crate::pane::Kind;
use serde_json::json;
use std::path::{Path, PathBuf};

const NAME: &str = "dawsha-missions";
const FLAG: &str = "--missions-mcp";
const HTTP_NAME: &str = "dawsha-http";
const HTTP_FLAG: &str = "--http-mcp";
const PLAN_NAME: &str = "dawsha-plan";
const PLAN_FLAG: &str = "--plan-mcp";
const CHECKS_NAME: &str = "dawsha-checks";
const CHECKS_FLAG: &str = "--checks-mcp";
const NOTES_NAME: &str = "dawsha-notes";
const NOTES_FLAG: &str = "--notes-mcp";
const DB_NAME: &str = "dawsha-db";
const DB_FLAG: &str = "--db-mcp";
const KNOWLEDGE_NAME: &str = "dawsha-knowledge";
const KNOWLEDGE_FLAG: &str = "--knowledge-mcp";
const FACTORY_NAME: &str = "dawsha-factory";
const FACTORY_FLAG: &str = "--factory-mcp";
const APP_NAME: &str = "dawsha-app";
const APP_FLAG: &str = "--app-mcp";
const PANE_ENV: &str = "['DAWSHA_PANE_ID','DAWSHA_PANE_TOKEN','DAWSHA_NATIVE_CLI_PIPE']";

/// Where the server's program and Claude's config file are, once both are ready.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct McpEntry {
    pub program: PathBuf,
    pub claude_config: PathBuf,
}

/// The servers every new agent pane can start with.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct SessionEntries {
    pub plan: McpEntry,
    pub checks: McpEntry,
    pub notes: McpEntry,
    pub db: McpEntry,
    pub knowledge: McpEntry,
    pub factory: McpEntry,
    pub app: McpEntry,
}

/// Writes Claude's config file for the server in `program`. Reads and writes the disk: call it off the window's thread.
pub fn prepare(folder: &Path, program: PathBuf) -> Result<McpEntry, String> {
    write(folder, program, NAME, FLAG, "missions-mcp", "Missions")
}

/// [`prepare`] for the plan server, the checks server, the notes server and the database server.
pub fn prepare_session(folder: &Path, program: PathBuf) -> Result<SessionEntries, String> {
    let plan = write(
        folder,
        program.clone(),
        PLAN_NAME,
        PLAN_FLAG,
        "plan-mcp",
        "their plan",
    )?;
    let checks = write(
        folder,
        program.clone(),
        CHECKS_NAME,
        CHECKS_FLAG,
        "checks-mcp",
        "checks",
    )?;
    let notes = write(
        folder,
        program.clone(),
        NOTES_NAME,
        NOTES_FLAG,
        "notes-mcp",
        "your notes",
    )?;
    let db = write(
        folder,
        program.clone(),
        DB_NAME,
        DB_FLAG,
        "db-mcp",
        "your databases",
    )?;
    let knowledge = write_always(
        folder,
        program.clone(),
        KNOWLEDGE_NAME,
        KNOWLEDGE_FLAG,
        "knowledge-mcp",
        "shared facts",
    )?;
    let app = write(
        folder,
        program.clone(),
        APP_NAME,
        APP_FLAG,
        "app-mcp",
        "costs, releases and clean-up",
    )?;
    let factory = write(
        folder,
        program,
        FACTORY_NAME,
        FACTORY_FLAG,
        "factory-mcp",
        "the inbox and runs",
    )?;
    Ok(SessionEntries {
        plan,
        checks,
        notes,
        db,
        knowledge,
        factory,
        app,
    })
}

/// [`prepare`] for the HTTP workspace tools.
pub fn prepare_http(folder: &Path, program: PathBuf) -> Result<McpEntry, String> {
    write(folder, program, HTTP_NAME, HTTP_FLAG, "http-mcp", "HTTP")
}

fn write(
    folder: &Path,
    program: PathBuf,
    name: &str,
    flag: &str,
    stem: &str,
    feature: &str,
) -> Result<McpEntry, String> {
    write_entry(folder, program, name, flag, stem, feature, false)
}

/// [`write`] for a server whose tools Claude keeps at hand instead of searching for them.
fn write_always(
    folder: &Path,
    program: PathBuf,
    name: &str,
    flag: &str,
    stem: &str,
    feature: &str,
) -> Result<McpEntry, String> {
    write_entry(folder, program, name, flag, stem, feature, true)
}

fn write_entry(
    folder: &Path,
    program: PathBuf,
    name: &str,
    flag: &str,
    stem: &str,
    feature: &str,
    always: bool,
) -> Result<McpEntry, String> {
    if !program.is_file() {
        return Err(format!(
            "The dawsha program is not beside Dawsha, so agents cannot use {feature}."
        ));
    }
    let mut server = json!({
        "type": "stdio",
        "command": program.to_string_lossy(),
        "args": [flag],
    });
    if always {
        server["alwaysLoad"] = true.into();
    }
    let config = json!({ "mcpServers": { name: server } });
    let file = folder.join(format!("{stem}.json"));
    let temp = folder.join(format!("{stem}.{}.tmp", std::process::id()));
    std::fs::create_dir_all(folder)
        .and_then(|()| std::fs::write(&temp, config.to_string()))
        .and_then(|()| std::fs::rename(&temp, &file))
        .map_err(|error| format!("Could not prepare agent access to {feature}: {error}"))?;
    Ok(McpEntry {
        program,
        claude_config: file,
    })
}

/// The extra start arguments for an agent pane. The values hold no double quote, because they pass through `cmd.exe`.
pub fn args(entry: &McpEntry, kind: Kind) -> Vec<String> {
    start_args(entry, kind, NAME, FLAG)
}

/// [`args`] for the HTTP workspace tools.
pub fn http_args(entry: &McpEntry, kind: Kind) -> Vec<String> {
    start_args(entry, kind, HTTP_NAME, HTTP_FLAG)
}

/// [`args`] for the plan server.
pub fn plan_args(entry: &McpEntry, kind: Kind) -> Vec<String> {
    start_args(entry, kind, PLAN_NAME, PLAN_FLAG)
}

/// [`args`] for the checks server.
pub fn checks_args(entry: &McpEntry, kind: Kind) -> Vec<String> {
    start_args(entry, kind, CHECKS_NAME, CHECKS_FLAG)
}

/// [`args`] for the notes server.
pub fn notes_args(entry: &McpEntry, kind: Kind) -> Vec<String> {
    start_args(entry, kind, NOTES_NAME, NOTES_FLAG)
}

/// [`args`] for the database server.
pub fn db_args(entry: &McpEntry, kind: Kind) -> Vec<String> {
    start_args(entry, kind, DB_NAME, DB_FLAG)
}

/// [`args`] for the shared facts server.
pub fn knowledge_args(entry: &McpEntry, kind: Kind) -> Vec<String> {
    start_args(entry, kind, KNOWLEDGE_NAME, KNOWLEDGE_FLAG)
}

/// [`args`] for the inbox and runs server.
pub fn factory_args(entry: &McpEntry, kind: Kind) -> Vec<String> {
    start_args(entry, kind, FACTORY_NAME, FACTORY_FLAG)
}

/// [`args`] for the costs, releases and clean-up server.
pub fn app_args(entry: &McpEntry, kind: Kind) -> Vec<String> {
    start_args(entry, kind, APP_NAME, APP_FLAG)
}

/// Whether a start argument gives the Orchestrator's own server, which only a session of a run has.
pub fn is_of_a_run(arg: &str) -> bool {
    arg.contains("mcp_servers.dawsha-orchestrator.")
        || (arg.starts_with("--mcp-config=")
            && (arg.ends_with("orchestrator-mcp.json") || arg.ends_with("worker-mcp.json")))
}

fn start_args(entry: &McpEntry, kind: Kind, name: &str, flag: &str) -> Vec<String> {
    match kind {
        Kind::Claude => vec![format!(
            "--mcp-config={}",
            entry.claude_config.to_string_lossy()
        )],
        Kind::Codex => codex_args(&entry.program.to_string_lossy(), name, flag),
        Kind::Shell | Kind::Antigravity => Vec::new(),
    }
}

fn codex_args(program: &str, name: &str, flag: &str) -> Vec<String> {
    // A TOML literal string cannot hold a quote, and cmd.exe would expand a percent sign.
    if program.contains(['\'', '%', '"']) {
        return Vec::new();
    }
    let key = format!("mcp_servers.{name}");
    [
        format!("{key}.command='{program}'"),
        format!("{key}.args=['{flag}']"),
        format!("{key}.env_vars={PANE_ENV}"),
        format!("{key}.startup_timeout_sec=30"),
        format!("{key}.tool_timeout_sec=150"),
    ]
    .into_iter()
    .flat_map(|value| ["-c".to_string(), value])
    .collect()
}

const ORCHESTRATOR_NAME: &str = "dawsha-orchestrator";
const PLANNER_FLAG: &str = "--orchestrator-mcp";
const WORKER_FLAG: &str = "--worker-mcp";

/// [`prepare`] for the Orchestrator's server: the entry of its own session and the one of its tasks.
pub fn prepare_orchestrator(
    folder: &Path,
    program: PathBuf,
) -> Result<(McpEntry, McpEntry), String> {
    let planner = write(
        folder,
        program.clone(),
        ORCHESTRATOR_NAME,
        PLANNER_FLAG,
        "orchestrator-mcp",
        "the Orchestrator",
    )?;
    let worker = write(
        folder,
        program,
        ORCHESTRATOR_NAME,
        WORKER_FLAG,
        "worker-mcp",
        "the Orchestrator",
    )?;
    Ok((planner, worker))
}

/// [`args`] for the Orchestrator's server.
pub fn orchestrator_args(entry: &McpEntry, kind: Kind, planner: bool) -> Vec<String> {
    let flag = if planner { PLANNER_FLAG } else { WORKER_FLAG };
    start_args(entry, kind, ORCHESTRATOR_NAME, flag)
}
