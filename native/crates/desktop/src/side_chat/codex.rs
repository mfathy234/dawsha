//! Turns every MCP server off for a Codex side chat, and finds the session such a copy wrote.

use super::{load_markers, save_markers, valid_session_id, CopyMarker};
use crate::agent_program::{find, AgentProgram};
use crate::missions_ui::locator::Search;
use crate::pane::Kind;
use serde_json::Value;
use std::io::{BufRead, Read};
use std::path::{Path, PathBuf};
use std::process::{Child, Command, ExitStatus, Stdio};
use std::time::{Duration, Instant, SystemTime};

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
    pub(super) fn args(&self) -> &[String] {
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
    let mut command = Command::new(program);
    command
        .args(args)
        .current_dir(home)
        .stdin(Stdio::null())
        .stdout(Stdio::piped())
        .stderr(Stdio::piped());
    #[cfg(windows)]
    {
        use std::os::windows::process::CommandExt;
        command.creation_flags(0x0800_0000);
    }
    let mut child = command
        .spawn()
        .map_err(|_| "Codex could not check its MCP servers.".to_string())?;
    let stdout = child
        .stdout
        .take()
        .ok_or_else(|| "Codex output was unavailable.".to_string())?;
    let stderr = child
        .stderr
        .take()
        .ok_or_else(|| "Codex output was unavailable.".to_string())?;
    let out_reader = std::thread::spawn(move || read_process_output(stdout));
    let err_reader = std::thread::spawn(move || read_process_output(stderr));
    let status = wait_codex_list(&mut child, limit)?;
    let output = out_reader
        .join()
        .map_err(|_| "Codex output could not be read.".to_string())?
        .map_err(|_| "Codex output could not be read.".to_string())?;
    err_reader
        .join()
        .map_err(|_| "Codex error output could not be read.".to_string())?
        .map_err(|_| "Codex error output could not be read.".to_string())?;
    if !status.success() {
        return Err("Codex could not list its MCP servers.".into());
    }
    String::from_utf8(output).map_err(|_| "Codex returned an unreadable MCP server list.".into())
}

fn wait_codex_list(child: &mut Child, limit: Duration) -> Result<ExitStatus, String> {
    let started = Instant::now();
    loop {
        match child.try_wait() {
            Ok(Some(status)) => return Ok(status),
            Ok(None) if started.elapsed() < limit => std::thread::sleep(Duration::from_millis(20)),
            Ok(None) => {
                end_tree(child);
                return Err("Codex MCP checks took longer than 10 seconds.".into());
            }
            Err(_) => {
                end_tree(child);
                return Err("Codex MCP checks could not finish.".into());
            }
        }
    }
}

fn read_process_output(reader: impl Read) -> std::io::Result<Vec<u8>> {
    let mut bytes = Vec::new();
    reader
        .take(MAX_CODEX_OUTPUT / 2 + 1)
        .read_to_end(&mut bytes)?;
    if bytes.len() as u64 > MAX_CODEX_OUTPUT / 2 {
        return Err(std::io::Error::new(
            std::io::ErrorKind::InvalidData,
            "Codex output exceeded the limit.",
        ));
    }
    Ok(bytes)
}

fn end_tree(child: &mut Child) {
    #[cfg(windows)]
    {
        use std::os::windows::process::CommandExt;
        let killer = Command::new("taskkill")
            .args(["/pid", &child.id().to_string(), "/t", "/f"])
            .creation_flags(0x0800_0000)
            .stdin(Stdio::null())
            .stdout(Stdio::null())
            .stderr(Stdio::null())
            .spawn();
        if let Ok(mut killer) = killer {
            let started = Instant::now();
            while matches!(killer.try_wait(), Ok(None))
                && started.elapsed() < Duration::from_secs(5)
            {
                std::thread::sleep(Duration::from_millis(20));
            }
        }
    }
    let _ = child.kill();
    let _ = child.try_wait();
}

/// Finds the earliest Codex fork from a source that began after this copy was launched.
pub fn codex_copy_id(
    home: &Path,
    source_id: &str,
    folder: &str,
    launched: SystemTime,
) -> Option<String> {
    if !dawsha_core::local_path::is_local(home)
        || !dawsha_core::local_path::stays_local(home)
        || !valid_session_id(source_id)
    {
        return None;
    }
    let launched_ms = i64::try_from(
        launched
            .duration_since(SystemTime::UNIX_EPOCH)
            .ok()?
            .as_millis(),
    )
    .ok()?;
    let mut found = Vec::new();
    collect_rollouts(&home.join("sessions"), 4, &mut found);
    found
        .into_iter()
        .filter_map(|path| copy_meta(&path, source_id, folder, launched, launched_ms))
        .min_by_key(|(begun, _)| *begun)
        .map(|(_, id)| id)
}

fn copy_meta(
    path: &Path,
    source_id: &str,
    folder: &str,
    launched: SystemTime,
    launched_ms: i64,
) -> Option<(i64, String)> {
    if !dawsha_core::local_path::is_local(path) || !dawsha_core::local_path::stays_local(path) {
        return None;
    }
    let metadata = std::fs::metadata(path).ok()?;
    if metadata.modified().ok()? <= launched {
        return None;
    }
    let mut first_line = Vec::new();
    std::io::BufReader::new(std::fs::File::open(path).ok()?)
        .take(256 * 1024)
        .read_until(b'\n', &mut first_line)
        .ok()?;
    let first = String::from_utf8(first_line).ok()?;
    let meta = dawsha_agents::codex::parse_meta(&first)?;
    let raw: Value = serde_json::from_str(&first).ok()?;
    let timestamp = raw.get("payload")?.get("timestamp")?.as_str()?;
    let begun = chrono::DateTime::parse_from_rfc3339(timestamp)
        .ok()?
        .timestamp_millis();
    (begun > launched_ms
        && meta.forked_from_id.as_deref() == Some(source_id)
        && dawsha_agents::codex::same_folder(&meta.cwd, folder))
    .then_some((begun, meta.session_id))
}

/// Saves the Codex fork started at `launched` once its session file appears.
pub fn save_codex_copy(
    home: &Path,
    source_id: &str,
    folder: &str,
    launched: SystemTime,
    markers_file: &Path,
) -> Result<Option<String>, String> {
    let Some(copy_session_id) = codex_copy_id(home, source_id, folder, launched) else {
        return Ok(None);
    };
    let mut markers = load_markers(markers_file)?;
    if !markers
        .iter()
        .any(|marker| marker.copy_session_id == copy_session_id)
    {
        markers.push(CopyMarker {
            source_session_id: source_id.to_string(),
            copy_session_id: copy_session_id.clone(),
        });
        save_markers(markers_file, &markers)?;
    }
    Ok(Some(copy_session_id))
}

fn collect_rollouts(folder: &Path, depth: usize, found: &mut Vec<PathBuf>) {
    if depth == 0 || !folder.is_dir() {
        return;
    }
    let Ok(entries) = std::fs::read_dir(folder) else {
        return;
    };
    for entry in entries.flatten() {
        let path = entry.path();
        if !dawsha_core::local_path::is_local(&path) || !dawsha_core::local_path::stays_local(&path)
        {
            continue;
        }
        if path.is_dir() && !path.is_symlink() {
            collect_rollouts(&path, depth - 1, found);
        } else if path.is_file()
            && path
                .file_name()
                .and_then(|name| name.to_str())
                .is_some_and(|name| dawsha_agents::codex::rollout_id(name).is_some())
        {
            found.push(path);
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::missions_ui::locator::Search;
    use crate::pane::Kind;
    use crate::side_chat::{command_at, SideChatRequest};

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
            account: None,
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
