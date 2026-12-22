//! Reads the focused session's growing transcript into its In this chat inventory.

use super::worker_log_cache::read_worker_text;
use dawsha_agents::inventory::{parse_inventory, ChatInventory, InventoryAgent, InventoryHelper};
use dawsha_sessions::timeline::log_locator;
use dawsha_sessions::SessionHomes;
use dawsha_timeline::log_tail::{LogAgent, LogRequest};
use std::path::Path;

/// Reads only a focused Claude or Codex transcript inside that agent's canonical log folder.
pub fn read_inventory(
    homes: Option<&SessionHomes>,
    agent_name: &str,
    session_id: &str,
    folder: &str,
) -> Result<ChatInventory, String> {
    let Some(homes) = homes else {
        return Ok(ChatInventory::default());
    };
    let (agent, root_path, parser_agent) = match agent_name {
        "claude" => (
            LogAgent::Claude,
            homes.claude_projects.clone(),
            InventoryAgent::Claude,
        ),
        "codex" => (
            LogAgent::Codex,
            homes.codex.join("sessions"),
            InventoryAgent::Codex,
        ),
        _ => return Ok(ChatInventory::default()),
    };
    let request = LogRequest {
        agent,
        session_id: Some(session_id.to_string()),
        folder: folder.to_string(),
        version: None,
    };
    let mut locate = log_locator(homes.clone());
    let Some(path) = locate(&request) else {
        return Ok(ChatInventory::default());
    };
    let root = std::fs::canonicalize(root_path)
        .map_err(|_| "The session log folder could not be resolved.".to_string())?;
    let path = std::fs::canonicalize(path)
        .map_err(|_| "The session log could not be resolved.".to_string())?;
    if !path.starts_with(&root) || !path.is_file() {
        return Err("The session log is outside its agent folder.".to_string());
    }
    let text = read_worker_text(Path::new(&path))?;
    let mut inventory = parse_inventory(parser_agent, &text);
    if agent == LogAgent::Claude {
        read_claude_helpers(&mut inventory, &path, session_id)?;
    } else if agent == LogAgent::Codex {
        read_codex_helpers(&mut inventory, &homes.codex.join("sessions"), session_id)?;
    }
    resolve_pull_commands(&mut inventory, folder);
    inventory.generated_files =
        read_git_files(folder, &inventory.command_windows, &inventory.commits);
    Ok(inventory)
}

fn resolve_pull_commands(inventory: &mut ChatInventory, folder: &str) {
    for command in &inventory.pull_commands {
        let Some(url) = super::git_inventory::pull_request_url(
            folder,
            &command.cwd,
            &command.host,
            command.number,
        ) else {
            continue;
        };
        if let Some(existing) = inventory
            .pulls
            .iter_mut()
            .find(|pull| pull.url.eq_ignore_ascii_case(&url))
        {
            existing.state = command.action.clone();
            if !command.title.is_empty() {
                existing.title = command.title.clone();
            }
            existing.last_at_ms = command.at_ms;
        } else {
            inventory.pulls.push(dawsha_agents::inventory::PullRequest {
                url,
                title: command.title.clone(),
                state: command.action.clone(),
                last_at_ms: command.at_ms,
            });
        }
    }
    inventory
        .pulls
        .sort_by_key(|pull| std::cmp::Reverse(pull.last_at_ms));
    inventory.pulls.truncate(50);
}

/// Reads session-attributed committed and uncommitted files from the session's Git repositories.
pub fn read_git_files(
    folder: &str,
    windows: &[dawsha_agents::inventory::CommandWindow],
    commits: &[dawsha_agents::inventory::SessionCommit],
) -> Vec<dawsha_agents::inventory::GeneratedFile> {
    super::git_inventory::generated_files(folder, windows, commits)
}

fn read_claude_helpers(
    inventory: &mut ChatInventory,
    session_log: &Path,
    session_id: &str,
) -> Result<(), String> {
    let Some(project_dir) = session_log.parent() else {
        return Ok(());
    };
    let root = std::fs::canonicalize(project_dir)
        .map_err(|_| "The Claude project folder could not be resolved.".to_string())?;
    let helper_dir = root.join(session_id).join("subagents");
    let helper_dir = match std::fs::canonicalize(helper_dir) {
        Ok(path) if path.starts_with(&root) && path.is_dir() => path,
        Ok(_) => return Err("The Claude helper folder is outside its project.".to_string()),
        Err(error) if error.kind() == std::io::ErrorKind::NotFound => return Ok(()),
        Err(_) => return Err("The Claude helper folder could not be resolved.".to_string()),
    };
    let entries = std::fs::read_dir(&helper_dir)
        .map_err(|_| "The Claude helper folder could not be read.".to_string())?;
    let mut found = Vec::new();
    for entry in entries.filter_map(Result::ok) {
        let Some(name) = entry.file_name().to_str().map(str::to_string) else {
            continue;
        };
        let Some(id) = name
            .strip_prefix("agent-")
            .and_then(|value| value.strip_suffix(".meta.json"))
            .filter(|id| valid_helper_id(id))
        else {
            continue;
        };
        let meta_path = std::fs::canonicalize(entry.path())
            .map_err(|_| "A Claude helper file could not be resolved.".to_string())?;
        if !meta_path.starts_with(&helper_dir) || !meta_path.is_file() {
            continue;
        }
        let meta = std::fs::metadata(&meta_path)
            .map_err(|_| "A Claude helper file could not be inspected.".to_string())?;
        if meta.len() > 64 * 1024 {
            continue;
        }
        let details = std::fs::read_to_string(&meta_path)
            .map_err(|_| "A Claude helper file could not be read.".to_string())?;
        let Ok(details) = serde_json::from_str::<serde_json::Value>(&details) else {
            continue;
        };
        let transcript_path = helper_dir.join(format!("agent-{id}.jsonl"));
        let Ok(transcript_path) = std::fs::canonicalize(transcript_path) else {
            continue;
        };
        if !transcript_path.starts_with(&helper_dir) || !transcript_path.is_file() {
            continue;
        }
        let transcript = read_worker_text(&transcript_path)?;
        let started = first_time(&transcript);
        #[allow(clippy::map_or_identity)]
        let now = std::time::SystemTime::now()
            .duration_since(std::time::UNIX_EPOCH)
            .ok()
            .and_then(|elapsed| i64::try_from(elapsed.as_millis()).ok())
            .map_or(0, |value| value);
        let parsed = dawsha_agents::worker_logs::parse_worker_log(
            dawsha_agents::workers::AgentKind::Claude,
            id,
            details
                .get("description")
                .and_then(serde_json::Value::as_str)
                .map_or("Claude helper", |value| value),
            started,
            &transcript,
            now == 0
                || parsed_last_time(&transcript)
                    .is_some_and(|at| now.saturating_sub(at) < 15 * 60 * 1000),
        );
        let finished = details
            .get("finished")
            .and_then(serde_json::Value::as_bool)
            .is_some_and(|value| value);
        let status = if finished {
            "done"
        } else {
            worker_state(parsed.state)
        };
        found.push(InventoryHelper {
            id: id.to_string(),
            label: details
                .get("description")
                .and_then(serde_json::Value::as_str)
                .filter(|value| !value.trim().is_empty())
                .map_or("Claude helper", |value| value)
                .chars()
                .take(160)
                .collect(),
            kind: details
                .get("agentType")
                .and_then(serde_json::Value::as_str)
                .map_or("agent", |value| value)
                .to_string(),
            model: details
                .get("model")
                .and_then(serde_json::Value::as_str)
                .filter(|value| !value.trim().is_empty())
                .map_or(parsed.model.as_str(), |value| value)
                .to_string(),
            status: status.to_string(),
            tokens: parsed.tokens,
            activity: parsed.activity,
            recent: parsed.recent,
            result: parsed.result,
            started_at_ms: started,
            ended_at_ms: parsed.ended_at_ms,
        });
        let child_inventory = parse_inventory(InventoryAgent::Claude, &transcript);
        merge_child_inventory(inventory, child_inventory);
    }
    found.sort_by_key(|helper| std::cmp::Reverse(helper.started_at_ms));
    found.truncate(40);
    inventory.helpers = found;
    Ok(())
}

fn read_codex_helpers(
    inventory: &mut ChatInventory,
    sessions: &Path,
    parent_id: &str,
) -> Result<(), String> {
    let root = match std::fs::canonicalize(sessions) {
        Ok(root) => root,
        Err(error) if error.kind() == std::io::ErrorKind::NotFound => return Ok(()),
        Err(_) => return Err("The Codex sessions folder could not be resolved.".to_string()),
    };
    let mut files = Vec::new();
    collect_rollouts(&root, &root, 4, &mut files);
    let mut found = Vec::new();
    for path in files {
        let first = dawsha_timeline::log_tail::read_lines(&path, 0, 64 * 1024)
            .map_err(|_| "A Codex helper log could not be read.".to_string())?;
        let Some(record) = first
            .text
            .lines()
            .find_map(|line| serde_json::from_str::<serde_json::Value>(line).ok())
        else {
            continue;
        };
        let Some(first_line) = first.text.lines().next() else {
            continue;
        };
        let Some(meta) = dawsha_agents::codex::parse_meta(first_line) else {
            continue;
        };
        if !meta.subagent || !valid_helper_id(&meta.session_id) {
            continue;
        }
        let payload = record
            .get("payload")
            .map_or(&serde_json::Value::Null, |value| value);
        let parent = payload
            .pointer("/source/subagent/thread_spawn/parent_thread_id")
            .or_else(|| payload.get("parent_thread_id"))
            .and_then(serde_json::Value::as_str);
        if parent != Some(parent_id) {
            continue;
        }
        let transcript = read_worker_text(&path)?;
        #[allow(clippy::map_or_identity)]
        let started = payload
            .get("timestamp")
            .and_then(serde_json::Value::as_str)
            .and_then(dawsha_timeline::transcript::parse_time)
            .map_or(0, |value| value);
        #[allow(clippy::map_or_identity)]
        let now = std::time::SystemTime::now()
            .duration_since(std::time::UNIX_EPOCH)
            .ok()
            .and_then(|elapsed| i64::try_from(elapsed.as_millis()).ok())
            .map_or(0, |value| value);
        let alive = now == 0
            || parsed_last_time(&transcript)
                .is_some_and(|at| now.saturating_sub(at) < 15 * 60 * 1000);
        let row = dawsha_agents::worker_logs::parse_worker_log(
            dawsha_agents::workers::AgentKind::Codex,
            &meta.session_id,
            &meta.cwd,
            started,
            &transcript,
            alive,
        );
        let agent_path = payload
            .pointer("/source/subagent/thread_spawn/agent_path")
            .or_else(|| payload.get("agent_path"))
            .and_then(serde_json::Value::as_str)
            .map_or("", |value| value);
        let nickname = payload
            .pointer("/source/subagent/thread_spawn/agent_nickname")
            .or_else(|| payload.get("agent_nickname"))
            .and_then(serde_json::Value::as_str)
            .map_or("", |value| value);
        let role = payload
            .pointer("/source/subagent/thread_spawn/agent_role")
            .or_else(|| payload.get("agent_role"))
            .and_then(serde_json::Value::as_str)
            .map_or("agent", |value| value);
        let label = [agent_path, nickname, role]
            .into_iter()
            .find(|value| !value.trim().is_empty())
            .map_or("Codex helper", |value| value);
        found.push(InventoryHelper {
            id: meta.session_id,
            label: label.chars().take(160).collect(),
            kind: role.to_string(),
            model: row.model,
            status: worker_state(row.state).to_string(),
            tokens: row.tokens,
            activity: row.activity,
            recent: row.recent,
            result: row.result,
            started_at_ms: started,
            ended_at_ms: row.ended_at_ms,
        });
        merge_child_inventory(
            inventory,
            parse_inventory(InventoryAgent::Codex, &transcript),
        );
    }
    found.sort_by_key(|helper| std::cmp::Reverse(helper.started_at_ms));
    found.truncate(40);
    inventory.helpers = found;
    Ok(())
}

fn merge_child_inventory(parent: &mut ChatInventory, child: ChatInventory) {
    parent.commands.count = parent.commands.count.saturating_add(child.commands.count);
    parent.commands.failed = parent.commands.failed.saturating_add(child.commands.failed);
    parent
        .commands
        .recent
        .extend(child.commands.recent.into_iter().map(|mut command| {
            command.by_helper = true;
            command
        }));
    parent
        .commands
        .recent
        .sort_by_key(|command| std::cmp::Reverse(command.at_ms));
    parent.commands.recent.truncate(100);
    for connector in child.connectors {
        if let Some(current) = parent
            .connectors
            .iter_mut()
            .find(|entry| entry.name == connector.name)
        {
            current.calls = current.calls.saturating_add(connector.calls);
            current.failed = current.failed.saturating_add(connector.failed);
            current.recent.extend(connector.recent);
            if current.recent.len() > 20 {
                current.recent.drain(..current.recent.len() - 20);
            }
        } else {
            parent.connectors.push(connector);
        }
    }
    for skill in child.skills {
        if let Some(current) = parent
            .skills
            .iter_mut()
            .find(|entry| entry.name == skill.name)
        {
            current.uses = current.uses.saturating_add(skill.uses);
        } else {
            parent.skills.push(skill);
        }
    }
    for file in child.files_read {
        if !parent.files_read.contains(&file) {
            parent.files_read.push(file);
        }
    }
    parent.command_windows.extend(child.command_windows);
    parent.commits.extend(child.commits);
    parent.pull_commands.extend(child.pull_commands);
    for pull in child.pulls {
        if !parent
            .pulls
            .iter()
            .any(|existing| existing.url.eq_ignore_ascii_case(&pull.url))
        {
            parent.pulls.push(pull);
        }
    }
    parent
        .connectors
        .sort_by(|left, right| left.name.cmp(&right.name));
    parent
        .skills
        .sort_by(|left, right| left.name.cmp(&right.name));
    parent.pulls.sort_by(|left, right| left.url.cmp(&right.url));
}

fn collect_rollouts(root: &Path, folder: &Path, depth: usize, files: &mut Vec<std::path::PathBuf>) {
    if depth == 0 {
        return;
    }
    let Ok(entries) = std::fs::read_dir(folder) else {
        return;
    };
    for entry in entries.filter_map(Result::ok) {
        let Ok(path) = std::fs::canonicalize(entry.path()) else {
            continue;
        };
        if !path.starts_with(root) {
            continue;
        }
        if path.is_dir() {
            collect_rollouts(root, &path, depth - 1, files);
        } else if path
            .file_name()
            .and_then(|name| name.to_str())
            .is_some_and(|name| name.starts_with("rollout-") && name.ends_with(".jsonl"))
        {
            files.push(path);
        }
    }
}

#[allow(clippy::map_or_identity)]
fn first_time(text: &str) -> i64 {
    text.lines()
        .find_map(|line| {
            let record = serde_json::from_str::<serde_json::Value>(line).ok()?;
            let timestamp = record
                .get("timestamp")
                .and_then(serde_json::Value::as_str)?;
            dawsha_timeline::transcript::parse_time(timestamp)
        })
        .map_or(0, |value| value)
}

fn parsed_last_time(text: &str) -> Option<i64> {
    text.lines()
        .filter_map(|line| {
            let record = serde_json::from_str::<serde_json::Value>(line).ok()?;
            let timestamp = record
                .get("timestamp")
                .and_then(serde_json::Value::as_str)?;
            dawsha_timeline::transcript::parse_time(timestamp)
        })
        .max()
}

fn worker_state(state: dawsha_agents::worker_logs::WorkerState) -> &'static str {
    match state {
        dawsha_agents::worker_logs::WorkerState::Running => "running",
        dawsha_agents::worker_logs::WorkerState::Done => "done",
        dawsha_agents::worker_logs::WorkerState::Stopped => "stopped",
        dawsha_agents::worker_logs::WorkerState::Failed => "failed",
    }
}

fn valid_helper_id(id: &str) -> bool {
    !id.is_empty()
        && id.len() <= 64
        && id.chars().all(|character| {
            character.is_ascii_alphanumeric() || character == '_' || character == '-'
        })
}
