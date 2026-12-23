//! Gives a new Claude or Codex pane the `dawsha-missions` MCP server. No user-level agent config is touched.

use crate::pane::Kind;
use serde_json::json;
use std::path::{Path, PathBuf};

const NAME: &str = "dawsha-missions";
const FLAG: &str = "--missions-mcp";
const PANE_ENV: &str = "['DAWSHA_PANE_ID','DAWSHA_PANE_TOKEN','DAWSHA_NATIVE_CLI_PIPE']";

/// Where the server's program and Claude's config file are, once both are ready.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct McpEntry {
    pub program: PathBuf,
    pub claude_config: PathBuf,
}

/// Writes Claude's config file for the server in `program`. Reads and writes the disk: call it off the window's thread.
pub fn prepare(folder: &Path, program: PathBuf) -> Result<McpEntry, String> {
    if !program.is_file() {
        return Err(
            "The dawsha program is not beside Dawsha Native, so agents cannot use Missions.".into(),
        );
    }
    let config = json!({ "mcpServers": { NAME: {
        "type": "stdio",
        "command": program.to_string_lossy(),
        "args": [FLAG],
    } } });
    let file = folder.join("missions-mcp.json");
    let temp = folder.join(format!("missions-mcp.{}.tmp", std::process::id()));
    std::fs::create_dir_all(folder)
        .and_then(|()| std::fs::write(&temp, config.to_string()))
        .and_then(|()| std::fs::rename(&temp, &file))
        .map_err(|error| format!("Could not prepare agent access to Missions: {error}"))?;
    Ok(McpEntry {
        program,
        claude_config: file,
    })
}

/// The extra start arguments for an agent pane. The values hold no double quote, because they pass through `cmd.exe`.
pub fn args(entry: &McpEntry, kind: Kind) -> Vec<String> {
    match kind {
        Kind::Claude => vec![format!(
            "--mcp-config={}",
            entry.claude_config.to_string_lossy()
        )],
        Kind::Codex => codex_args(&entry.program.to_string_lossy()),
        Kind::Shell | Kind::Antigravity => Vec::new(),
    }
}

fn codex_args(program: &str) -> Vec<String> {
    // A TOML literal string cannot hold a quote, and cmd.exe would expand a percent sign.
    if program.contains(['\'', '%', '"']) {
        return Vec::new();
    }
    let key = format!("mcp_servers.{NAME}");
    [
        format!("{key}.command='{program}'"),
        format!("{key}.args=['{FLAG}']"),
        format!("{key}.env_vars={PANE_ENV}"),
        format!("{key}.startup_timeout_sec=30"),
        format!("{key}.tool_timeout_sec=150"),
    ]
    .into_iter()
    .flat_map(|value| ["-c".to_string(), value])
    .collect()
}
