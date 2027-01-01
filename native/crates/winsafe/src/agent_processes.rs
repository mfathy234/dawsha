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
    /// Process creation time for reused-pid validation.
    pub started_at: SystemTime,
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
    let rows = crate::process_tree::process_snapshot()?;
    let mut parsed = Vec::new();
    let mut starts = std::collections::HashMap::new();
    for row in &rows {
        let Some(agent) = kind_from_name(&row.image) else {
            continue;
        };
        let Some(created) = row.created else {
            continue;
        };
        if crate::is_current_user_agent_worker(row.pid, agent == AgentKind::Codex) != Some(true) {
            continue;
        }
        let Some(environment) = crate::agent_process_environment(row.pid) else {
            continue;
        };
        let Some(started_at) = system_time(created) else {
            continue;
        };
        if environment.started_at != started_at {
            continue;
        }
        starts.insert(row.pid, created);
        parsed.push(WorkerProcess {
            pid: row.pid,
            parent_pid: row.parent_pid,
            agent,
            started_at,
            cwd: environment.current_directory,
            claude_id: environment.claude_session_id,
            codex_id: environment.codex_thread_id,
        });
    }
    let workers_and_starts = parsed
        .iter()
        .filter_map(|worker| Some((worker.parent_pid, *starts.get(&worker.pid)?)))
        .collect::<Vec<_>>();
    let mut ancestors: Vec<AgentAncestor> = Vec::new();
    for (parent, created) in workers_and_starts {
        for row in parents_of(&rows, parent, created) {
            if ancestors.iter().any(|entry| entry.pid == row.pid) {
                continue;
            }
            ancestors.push(AgentAncestor {
                pid: row.pid,
                parent_pid: row.parent_pid,
                agent: kind_from_name(&row.image),
                started_at: system_time(row.created?)?,
            });
        }
    }
    Some(ProcessSnapshot {
        workers: parsed,
        ancestors,
    })
}

/// The chain of parents above a process created at `created`, nearest first. A process id that was reused by a younger
/// process is not a parent, so the chain ends there.
#[cfg(windows)]
fn parents_of(
    rows: &[crate::process_tree::ProcessEntry],
    mut parent: u32,
    mut created: u64,
) -> Vec<&crate::process_tree::ProcessEntry> {
    let mut chain = Vec::new();
    for _ in 0..32 {
        let Some(row) = rows.iter().find(|row| row.pid == parent && parent != 0) else {
            break;
        };
        let Some(older) = row.created.filter(|older| *older <= created) else {
            break;
        };
        chain.push(row);
        created = older;
        parent = row.parent_pid;
    }
    chain
}

/// The kind of the nearest agent above a worker. A wrapper of the same launch is passed over, and a younger process
/// holding a reused parent id ends the search.
pub fn nearest_agent(snapshot: &ProcessSnapshot, worker: &WorkerProcess) -> Option<AgentKind> {
    let mut parent = worker.parent_pid;
    let mut created = worker.started_at;
    for _ in 0..32 {
        let found = snapshot
            .ancestors
            .iter()
            .find(|entry| entry.pid == parent && parent != worker.pid)?;
        if found.started_at > created {
            return None;
        }
        let same_launch = snapshot.workers.iter().any(|twin| {
            twin.pid == found.pid
                && twin.agent == worker.agent
                && twin.claude_id == worker.claude_id
                && twin.codex_id == worker.codex_id
        });
        if let Some(agent) = found.agent.filter(|_| !same_launch) {
            return Some(agent);
        }
        created = found.started_at;
        parent = found.parent_pid;
    }
    None
}

#[cfg(windows)]
fn system_time(filetime_ticks: u64) -> Option<SystemTime> {
    let unix_ticks = filetime_ticks.checked_sub(116_444_736_000_000_000)?;
    SystemTime::UNIX_EPOCH.checked_add(std::time::Duration::from_nanos(
        unix_ticks.checked_mul(100)?,
    ))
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
pub(crate) fn is_worker_command(agent: AgentKind, command_line: &str) -> bool {
    let mut chars = command_line.chars();
    let mut quoted = false;
    for character in chars.by_ref() {
        match character {
            '"' => quoted = !quoted,
            value if value.is_whitespace() && !quoted => break,
            _ => {}
        }
    }
    let mut words = Vec::new();
    let mut word = String::new();
    quoted = false;
    for character in chars {
        match character {
            '"' => quoted = !quoted,
            value if value.is_whitespace() && !quoted => {
                if !word.is_empty() {
                    words.push(std::mem::take(&mut word));
                }
            }
            value if !quoted => word.push(value),
            _ => {}
        }
    }
    if !word.is_empty() {
        words.push(word);
    }
    if words
        .iter()
        .any(|word| word == "--app-server" || word == "app-server")
    {
        return false;
    }
    match agent {
        AgentKind::Claude => words.iter().any(|word| word == "-p" || word == "--print"),
        AgentKind::Codex => words.iter().any(|word| word == "exec"),
    }
}

#[cfg(all(test, windows))]
mod tests {
    //! Command classification uses fake command lines; the parent chain uses invented rows.

    use super::{is_worker_command, parents_of, AgentKind};
    use crate::process_tree::ProcessEntry;

    #[test]
    fn a_reused_process_id_is_not_a_parent() {
        let row = |pid, parent_pid, created| ProcessEntry {
            pid,
            parent_pid,
            created: Some(created),
            image: "cmd.exe".into(),
        };
        let rows = [row(7, 6, 90), row(6, 0, 200)];
        let pids = parents_of(&rows, 7, 100)
            .iter()
            .map(|row| row.pid)
            .collect::<Vec<_>>();
        assert_eq!(pids, [7]);
        assert!(parents_of(&rows, 6, 100).is_empty());
    }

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
