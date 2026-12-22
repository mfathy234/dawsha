//! Lists non-interactive Claude and Codex processes and their agent ancestors.

use std::time::SystemTime;

/// An agent family found in the current user's process tree.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum AgentKind {
    /// Claude Code.
    Claude,
    /// Codex.
    Codex,
}

/// A non-interactive agent process with its only approved inherited environment values.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct WorkerProcess {
    /// Operating system process id.
    pub pid: u32,
    /// Operating system parent process id.
    pub parent_pid: u32,
    /// Agent executable kind.
    pub agent: AgentKind,
    /// Process creation time.
    pub started_at: SystemTime,
    /// Current working directory read from process parameters.
    pub cwd: String,
    /// Claude session id inherited by this process.
    pub claude_id: Option<String>,
    /// Codex thread id inherited by this process.
    pub codex_id: Option<String>,
}

/// An agent ancestor used only to decide which inherited id names a worker's parent.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct AgentAncestor {
    /// Operating system process id.
    pub pid: u32,
    /// Operating system parent process id.
    pub parent_pid: u32,
    /// Agent executable kind, when this ancestor is Claude or Codex.
    pub agent: Option<AgentKind>,
}

/// The worker processes and their agent ancestors.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct ProcessSnapshot {
    /// Non-interactive Claude and Codex processes of the current user.
    pub workers: Vec<WorkerProcess>,
    /// Ancestors of those workers, with no command lines or environment values.
    pub ancestors: Vec<AgentAncestor>,
}

/// Reads a process snapshot. Non-Windows builds do not inspect processes.
#[cfg(not(windows))]
pub fn snapshot() -> Result<ProcessSnapshot, String> {
    Ok(ProcessSnapshot::default())
}

/// Reads a process snapshot without returning command lines, tokens, or unapproved environment values.
#[cfg(windows)]
pub fn snapshot() -> Result<ProcessSnapshot, String> {
    read_windows_snapshot()
        .ok_or_else(|| "The current user's agent processes could not be read.".to_string())
}

#[cfg(windows)]
fn read_windows_snapshot() -> Option<ProcessSnapshot> {
    use serde_json::Value;
    use std::process::Command;

    let script = r#"$ErrorActionPreference='Stop'; $me=[Security.Principal.WindowsIdentity]::GetCurrent().Name; $all=Get-CimInstance Win32_Process -Property ProcessId,ParentProcessId,Name,CommandLine; $rows=@(); foreach($p in $all){ try { $owner=$p.GetOwner(); if($owner.ReturnValue -ne 0 -or (($owner.Domain+'\'+$owner.User) -ine $me)){continue} } catch { continue }; $agent=$p.Name -in @('claude.exe','codex.exe'); $rows+=@{pid=[uint32]$p.ProcessId; parent_pid=[uint32]$p.ParentProcessId; name=$(if($agent){$p.Name}else{''}); command_line=$(if($agent){[string]$p.CommandLine}else{''})} }; ConvertTo-Json -Compress -Depth 3 -InputObject @($rows)"#;
    let output = Command::new(
        std::env::var_os("SystemRoot")?
            .to_string_lossy()
            .to_string()
            + r"\System32\WindowsPowerShell\v1.0\powershell.exe",
    )
    .args(["-NoProfile", "-NonInteractive", "-Command", script])
    .output()
    .ok()?;
    if !output.status.success() {
        return None;
    }
    let raw: Value = serde_json::from_slice(&output.stdout).ok()?;
    let rows = raw.as_array()?;
    let mut parsed = Vec::new();
    for row in rows {
        let Some(pid) = row
            .get("pid")
            .and_then(Value::as_u64)
            .and_then(|v| u32::try_from(v).ok())
        else {
            continue;
        };
        let Some(parent_pid) = row
            .get("parent_pid")
            .and_then(Value::as_u64)
            .and_then(|v| u32::try_from(v).ok())
        else {
            continue;
        };
        let Some(name) = row.get("name").and_then(Value::as_str) else {
            continue;
        };
        let Some(agent) = kind_from_name(name) else {
            continue;
        };
        let Some(command_line) = row.get("command_line").and_then(Value::as_str) else {
            continue;
        };
        if !is_worker_command(agent, command_line) {
            continue;
        }
        let Some(environment) = crate::agent_process_environment(pid) else {
            continue;
        };
        let started_at = environment.started_at;
        parsed.push(WorkerProcess {
            pid,
            parent_pid,
            agent,
            started_at,
            cwd: environment.current_directory,
            claude_id: environment.claude_session_id,
            codex_id: environment.codex_thread_id,
        });
    }
    let mut ancestors = Vec::new();
    for worker in &parsed {
        let mut parent = worker.parent_pid;
        for _ in 0..32 {
            if parent == 0
                || ancestors
                    .iter()
                    .any(|entry: &AgentAncestor| entry.pid == parent)
            {
                break;
            }
            let Some(row) = rows
                .iter()
                .find(|row| row.get("pid").and_then(Value::as_u64) == Some(u64::from(parent)))
            else {
                break;
            };
            #[allow(clippy::unnecessary_option_map_or_else)]
            let parent_pid = row
                .get("parent_pid")
                .and_then(Value::as_u64)
                .and_then(|v| u32::try_from(v).ok())
                .map_or_else(|| 0_u32, |value| value);
            let name = row
                .get("name")
                .and_then(Value::as_str)
                .map_or("", |value| value);
            ancestors.push(AgentAncestor {
                pid: parent,
                parent_pid,
                agent: kind_from_name(name),
            });
            parent = parent_pid;
        }
    }
    Some(ProcessSnapshot {
        workers: parsed,
        ancestors,
    })
}

#[cfg(windows)]
fn kind_from_name(name: &str) -> Option<AgentKind> {
    if name.eq_ignore_ascii_case("claude.exe") {
        Some(AgentKind::Claude)
    } else if name.eq_ignore_ascii_case("codex.exe") {
        Some(AgentKind::Codex)
    } else {
        None
    }
}

#[cfg(windows)]
fn is_worker_command(agent: AgentKind, command_line: &str) -> bool {
    let mut args = Vec::new();
    let mut word = String::new();
    let mut quoted = false;
    for character in command_line.chars() {
        match character {
            '"' => quoted = !quoted,
            value if value.is_whitespace() && !quoted => {
                if !word.is_empty() {
                    args.push(std::mem::take(&mut word));
                }
            }
            value => word.push(value),
        }
    }
    if !word.is_empty() {
        args.push(word);
    }
    let rest = args.iter().skip(1);
    if args
        .iter()
        .any(|arg| arg == "--app-server" || arg == "app-server")
    {
        return false;
    }
    match agent {
        AgentKind::Claude => rest.into_iter().any(|arg| arg == "-p" || arg == "--print"),
        AgentKind::Codex => rest.into_iter().any(|arg| arg == "exec"),
    }
}

#[cfg(test)]
mod tests {
    //! Command classification uses fake command lines and never queries processes.

    use super::{is_worker_command, AgentKind};

    #[test]
    fn only_non_interactive_agent_commands_are_workers() {
        assert!(is_worker_command(
            AgentKind::Codex,
            r#""C:\Tools\codex.exe" exec --full-auto"#
        ));
        assert!(is_worker_command(
            AgentKind::Claude,
            r#""C:\Tools\claude.exe" --print hello"#
        ));
        assert!(!is_worker_command(
            AgentKind::Codex,
            r#""C:\Tools\codex.exe""#
        ));
        assert!(!is_worker_command(
            AgentKind::Codex,
            r#""C:\Tools\codex.exe" --app-server"#
        ));
        assert!(!is_worker_command(
            AgentKind::Claude,
            r#""C:\Tools\claude.exe" --interactive"#
        ));
    }
}
