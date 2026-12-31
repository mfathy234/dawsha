//! Turns every MCP server off for a Codex side chat.

use crate::agent_program::{find, AgentProgram};
use crate::missions_ui::locator::Search;
use crate::pane::Kind;
use serde_json::Value;
use std::io::Read;
use std::path::{Path, PathBuf};
use std::time::{Duration, Instant};

const CODEX_CHECK_LIMIT: Duration = Duration::from_secs(10);
const MAX_CODEX_OUTPUT: u64 = 1024 * 1024;
const PROJECT_MCP_MESSAGE: &str =
    "This project has its own MCP servers for Codex, and a side chat cannot turn them off.";

/// Proof that Codex MCP servers were checked and disabled for a fork.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct CodexMcpOff {
    args: Vec<String>,
}

impl CodexMcpOff {
    pub(crate) fn args(&self) -> &[String] {
        &self.args
    }
}

/// Builds Codex config arguments that disable every enabled MCP server in list output.
pub fn codex_mcp_disable_args(output: &str) -> Result<Vec<String>, String> {
    let servers = parse_mcp_list(output)?;
    let mut args = Vec::new();
    for server in servers {
        let name = server
            .get("name")
            .and_then(Value::as_str)
            .ok_or_else(|| "Codex returned an MCP server without a name.".to_string())?;
        let enabled = server
            .get("enabled")
            .and_then(Value::as_bool)
            .ok_or_else(|| format!("Codex returned an invalid enabled value for {name}."))?;
        if enabled {
            if name.is_empty()
                || !name
                    .bytes()
                    .all(|byte| byte.is_ascii_alphanumeric() || matches!(byte, b'-' | b'_'))
            {
                return Err(format!(
                    "Codex MCP server name {name:?} cannot be disabled safely."
                ));
            }
            args.push("-c".into());
            args.push(format!("mcp_servers.{name}.enabled=false"));
        }
    }
    Ok(args)
}

/// Confirms Codex reports every MCP server disabled.
pub fn codex_mcp_all_disabled(output: &str) -> Result<(), String> {
    for server in parse_mcp_list(output)? {
        let name = server
            .get("name")
            .and_then(Value::as_str)
            .unwrap_or("unnamed server");
        if server.get("enabled").and_then(Value::as_bool) != Some(false) {
            return Err(format!("Codex MCP server {name} is still enabled."));
        }
    }
    Ok(())
}

fn parse_mcp_list(output: &str) -> Result<Vec<Value>, String> {
    let servers: Value = serde_json::from_str(output)
        .map_err(|_| "Codex returned an unreadable MCP server list.".to_string())?;
    servers
        .as_array()
        .cloned()
        .ok_or_else(|| "Codex returned an invalid MCP server list.".into())
}

/// Runs the two MCP checks away from the UI thread, before a Codex copy starts.
pub async fn check_codex_mcp_background(
    program: AgentProgram,
    home: PathBuf,
    folder: PathBuf,
) -> Result<CodexMcpOff, String> {
    tokio::task::spawn_blocking(move || check_codex_mcp(&program, &home, &folder))
        .await
        .map_err(|_| "The Codex MCP check did not finish.".to_string())?
}

/// Finds Codex and checks its MCP servers off the UI thread before starting a copy.
pub async fn check_codex_mcp_for(
    configured: Option<&str>,
    search: Search,
    home: PathBuf,
    folder: &str,
) -> Result<CodexMcpOff, String> {
    let folder_path = Path::new(folder);
    if !dawsha_core::local_path::is_local(&home) {
        return Err("The Codex home folder is not a local folder that is still there.".into());
    }
    if !dawsha_core::local_path::is_local(folder_path) {
        return Err("The conversation folder is not a local folder that is still there.".into());
    }
    if configured.is_some_and(|value| !dawsha_core::local_path::is_local(Path::new(value.trim()))) {
        return Err("The Codex program path must be local.".into());
    }
    check_local_path(
        &home,
        "The Codex home folder is not a local folder that is still there.",
    )?;
    check_local_path(
        folder_path,
        "The conversation folder is not a local folder that is still there.",
    )?;
    let args = [
        "--disable",
        "plugins",
        "--disable",
        "apps",
        "mcp",
        "list",
        "--json",
    ]
    .map(str::to_string);
    let program = find(Kind::Codex, configured, &args, &search)?;
    check_codex_mcp_background(program, home, PathBuf::from(folder)).await
}

fn check_codex_mcp(
    program: &AgentProgram,
    home: &Path,
    folder: &Path,
) -> Result<CodexMcpOff, String> {
    check_local_path(
        folder,
        "The conversation folder is not a local folder that is still there.",
    )?;
    if project_has_mcp_config(folder, home) {
        return Err(PROJECT_MCP_MESSAGE.into());
    }
    check_local_path(
        home,
        "The Codex home folder is not a local folder that is still there.",
    )?;
    let base = ["--disable", "plugins", "--disable", "apps"];
    let list = ["mcp", "list", "--json"];
    let first_args = program
        .before
        .iter()
        .map(String::as_str)
        .chain(base)
        .chain(list)
        .map(str::to_string)
        .collect::<Vec<_>>();
    let started = Instant::now();
    let first = run_codex_list(&program.program, &first_args, home, CODEX_CHECK_LIMIT)?;
    let disable = codex_mcp_disable_args(&first)?;
    let second_args = program
        .before
        .iter()
        .map(String::as_str)
        .chain(base)
        .map(str::to_string)
        .chain(disable.iter().cloned())
        .chain(list.map(str::to_string))
        .collect::<Vec<_>>();
    let remaining = CODEX_CHECK_LIMIT.saturating_sub(started.elapsed());
    if remaining.is_zero() {
        return Err("Codex MCP checks took longer than 10 seconds.".into());
    }
    let second = run_codex_list(&program.program, &second_args, home, remaining)?;
    codex_mcp_all_disabled(&second)?;
    Ok(CodexMcpOff { args: disable })
}

fn check_local_path(path: &Path, message: &str) -> Result<(), String> {
    if !dawsha_core::local_path::is_local(path)
        || !dawsha_core::local_path::stays_local(path)
        || !path.is_dir()
    {
        return Err(message.into());
    }
    Ok(())
}

/// Looks in the folder and in those above it, up to the project's top folder. When git cannot name that one, it goes
/// on to the top of the drive. It stops at the home folder, whose settings the list of Codex does show.
fn project_has_mcp_config(folder: &Path, home: &Path) -> bool {
    // Asked with the path as it was given: git does not read the long form that `canonicalize` makes.
    let root = dawsha_git::repo_root(&folder.to_string_lossy());
    let (Ok(folder), Ok(home)) = (folder.canonicalize(), home.canonicalize()) else {
        return true;
    };
    let root = root
        .map(PathBuf::from)
        .filter(|root| dawsha_core::local_path::is_local(root))
        .filter(|root| dawsha_core::local_path::stays_local(root))
        .and_then(|root| root.canonicalize().ok());
    for current in folder.ancestors() {
        if current == home {
            return false;
        }
        if config_has_mcp_servers(&current.join(".codex").join("config.toml")) {
            return true;
        }
        if root.as_deref() == Some(current) {
            return false;
        }
    }
    false
}

fn config_has_mcp_servers(config: &Path) -> bool {
    if !dawsha_core::local_path::is_local(config) || !dawsha_core::local_path::stays_local(config) {
        return true;
    }
    match std::fs::metadata(config) {
        Ok(metadata) if metadata.len() > MAX_CODEX_OUTPUT => true,
        Ok(_) => {
            let mut bytes = Vec::new();
            if std::fs::File::open(config)
                .and_then(|file| file.take(MAX_CODEX_OUTPUT + 1).read_to_end(&mut bytes))
                .is_err()
                || bytes.len() as u64 > MAX_CODEX_OUTPUT
            {
                return true;
            }
            let Ok(text) = String::from_utf8(bytes) else {
                return true;
            };
            let Ok(document) = text.parse::<toml_edit::DocumentMut>() else {
                return true;
            };
            document
                .get("mcp_servers")
                .is_some_and(|item| !item.is_none())
        }
        Err(error) if error.kind() == std::io::ErrorKind::NotFound => {
            std::fs::symlink_metadata(config).is_ok()
        }
        Err(_) => true,
    }
}

fn run_codex_list(
    program: &str,
    args: &[String],
    home: &Path,
    limit: Duration,
) -> Result<String, String> {
    let output = crate::agent_once::run_process(crate::agent_once::Run {
        program,
        args,
        folder: home,
        claude_home: None,
        input: None,
        limit,
        cancel: None,
        most: (MAX_CODEX_OUTPUT / 2, MAX_CODEX_OUTPUT / 2),
    })
    .map_err(|_| "Codex MCP checks could not finish.".to_string())?;
    if !output.status.success() {
        return Err("Codex could not list its MCP servers.".into());
    }
    String::from_utf8(output.stdout)
        .map_err(|_| "Codex returned an unreadable MCP server list.".into())
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::missions_ui::locator::Search;
    use crate::pane::Kind;
    use crate::side_chat::{command_at, SideChatRequest};
    use std::time::SystemTime;

    #[test]
    fn one_shot_codex_args_require_read_only_sandbox() {
        let checked = CodexMcpOff {
            args: vec!["-c".into(), "mcp_servers.demo.enabled=false".into()],
        };
        let args = crate::agent_once::codex_args(
            Some("12345678-1234-1234-1234-123456789abc"),
            None,
            None,
            &checked,
        )
        .expect("Codex args");
        assert!(args
            .windows(2)
            .any(|pair| pair[0] == "--sandbox" && pair[1] == "read-only"));
        assert!(args
            .windows(2)
            .any(|pair| pair[0] == "--disable" && pair[1] == "plugins"));
        assert_eq!(args.last().map(String::as_str), Some("-"));
        assert!(crate::agent_once::codex_args(None, Some("bad id"), None, &checked).is_err());
    }

    fn temp_folder(label: &str) -> PathBuf {
        std::env::temp_dir().join(format!(
            "dawsha-side-codex-{label}-{}-{}",
            std::process::id(),
            SystemTime::now()
                .duration_since(SystemTime::UNIX_EPOCH)
                .expect("clock")
                .as_nanos()
        ))
    }

    #[test]
    fn project_mcp_config_blocks_side_chat() {
        let folder = temp_folder("config");
        let config_dir = folder.join(".codex");
        std::fs::create_dir_all(&config_dir).expect("made-up config folder");
        std::fs::write(
            config_dir.join("config.toml"),
            "[mcp_servers.demo]\nenabled=true\n",
        )
        .expect("made-up config");
        let inside = folder.join("src");
        std::fs::create_dir_all(&inside).expect("made-up folder inside");
        assert!(project_has_mcp_config(&folder, &std::env::temp_dir()));
        assert!(project_has_mcp_config(&inside, &std::env::temp_dir()));
        let _ = std::fs::remove_dir_all(folder);
    }

    #[test]
    fn project_without_mcp_config_allows_check() {
        let folder = temp_folder("empty");
        std::fs::create_dir_all(&folder).expect("made-up folder");
        assert!(!project_has_mcp_config(&folder, &std::env::temp_dir()));
        let _ = std::fs::remove_dir_all(folder);
    }

    #[test]
    fn checked_server_switch_is_before_fork() {
        let folder = temp_folder("fork");
        std::fs::create_dir_all(&folder).expect("made-up folder");
        let request = SideChatRequest {
            kind: Kind::Codex,
            session_id: Some("12345678-1234-1234-1234-123456789abc".into()),
            begun: true,
            folder: folder.to_string_lossy().into_owned(),
            model: None,
        };
        let checked = CodexMcpOff {
            args: codex_mcp_disable_args(r#"[{"name":"local_mcp","enabled":true}]"#)
                .expect("enabled server switch"),
        };
        let search = Search {
            windows: false,
            path_dirs: Vec::new(),
            claude_dirs: Vec::new(),
            agy_dirs: Vec::new(),
        };
        let program = folder.join("codex.exe");
        std::fs::write(&program, "made up").expect("made-up program");
        let command = command_at(
            &request,
            Some(&program.to_string_lossy()),
            &search,
            &folder.join("markers.json"),
            Some(&checked),
        )
        .expect("Codex command");
        let switch = command
            .args
            .iter()
            .position(|arg| arg == "mcp_servers.local_mcp.enabled=false")
            .expect("MCP switch");
        let fork = command
            .args
            .iter()
            .position(|arg| arg == "fork")
            .expect("fork");
        assert!(switch < fork);
        let _ = std::fs::remove_dir_all(folder);
    }
}
