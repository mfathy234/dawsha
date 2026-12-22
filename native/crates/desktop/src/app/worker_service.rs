//! Finds cross-agent worker logs and returns the focused session's worker rows.

#[cfg(windows)]
use super::worker_log_cache::read_worker_text;
use dawsha_agents::worker_logs::WorkerRow;
#[cfg(windows)]
use dawsha_agents::worker_logs::{parse_worker_log, printed_ids_from_tool_results};
#[cfg(windows)]
use dawsha_agents::workers::{
    discover_session_logs, match_sessions, AgentKind, LinkFile, LinkRecord, ProcessRecord,
    SessionCandidate,
};
use dawsha_sessions::SessionHomes;
#[cfg(windows)]
use dawsha_winsafe::agent_processes::{AgentKind as NativeAgent, ProcessSnapshot};
use std::path::Path;
#[cfg(windows)]
use std::time::{SystemTime, UNIX_EPOCH};

/// Refreshes worker links and reads the worker transcripts for one focused agent session.
pub(super) fn read_workers(
    homes: Option<&SessionHomes>,
    data_dir: Option<&Path>,
    focused_agent: &str,
    focused_id: &str,
    focused_folder: &str,
) -> Result<Vec<WorkerRow>, String> {
    #[cfg(not(windows))]
    {
        let _ = (homes, data_dir, focused_agent, focused_id, focused_folder);
        return Ok(Vec::new());
    }
    #[cfg(windows)]
    {
        let Some(homes) = homes else {
            return Ok(Vec::new());
        };
        let Some(data_dir) = data_dir else {
            return Ok(Vec::new());
        };
        let snapshot = dawsha_winsafe::agent_processes::snapshot()?;
        let now = SystemTime::now();
        let candidates =
            discover_session_logs(&homes.claude_projects, &homes.codex.join("sessions"), now);
        let mut links = LinkFile::load(data_dir)?;
        let before = links.clone();
        discover_links(homes, &snapshot, &candidates, &mut links);
        link_printed_ids(
            homes,
            focused_agent,
            focused_id,
            focused_folder,
            &candidates,
            &mut links,
        )?;
        if links != before {
            links.save(data_dir)?;
        }
        rows_for_session(
            homes,
            &links,
            &snapshot,
            &candidates,
            focused_agent,
            focused_id,
        )
    }
}

#[cfg(windows)]
fn link_printed_ids(
    homes: &SessionHomes,
    parent_name: &str,
    parent_id: &str,
    folder: &str,
    candidates: &[SessionCandidate],
    links: &mut LinkFile,
) -> Result<(), String> {
    let Some(parent_agent) = parse_agent(parent_name) else {
        return Ok(());
    };
    let Some(path) = parent_log_path(homes, parent_agent, parent_id, folder) else {
        return Ok(());
    };
    let file = std::fs::File::open(path)
        .map_err(|_| "The parent session log could not be read.".to_string())?;
    let mut bytes = Vec::new();
    use std::io::Read;
    file.take(8 * 1024 * 1024)
        .read_to_end(&mut bytes)
        .map_err(|_| "The parent session log could not be read.".to_string())?;
    let text = String::from_utf8_lossy(&bytes);
    for id in printed_ids_from_tool_results(parent_agent, &text) {
        let candidate = candidates
            .iter()
            .find(|entry| entry.id == id)
            .cloned()
            .or_else(|| {
                dawsha_agents::workers::find_session_log(
                    AgentKind::Claude,
                    &id,
                    &homes.claude_projects,
                    &homes.codex.join("sessions"),
                )
            })
            .or_else(|| {
                dawsha_agents::workers::find_session_log(
                    AgentKind::Codex,
                    &id,
                    &homes.claude_projects,
                    &homes.codex.join("sessions"),
                )
            });
        let Some(candidate) = candidate else {
            continue;
        };
        let started = candidate
            .started
            .duration_since(UNIX_EPOCH)
            .ok()
            .and_then(|at| i64::try_from(at.as_millis()).ok())
            .ok_or_else(|| "A worker start time could not be read.".to_string())?;
        if let Some(link) = LinkRecord::new(
            candidate.agent,
            &candidate.id,
            parent_agent,
            parent_id,
            started,
        ) {
            links.push(link);
        }
    }
    Ok(())
}

#[cfg(windows)]
fn parent_log_path(
    homes: &SessionHomes,
    agent: AgentKind,
    id: &str,
    folder: &str,
) -> Option<std::path::PathBuf> {
    if id.is_empty()
        || id.len() > 128
        || !id
            .chars()
            .all(|ch| ch.is_ascii_alphanumeric() || ch == '_' || ch == '-')
    {
        return None;
    }
    let root_path = match agent {
        AgentKind::Claude => homes.claude_projects.clone(),
        AgentKind::Codex => homes.codex.join("sessions"),
    };
    let root = std::fs::canonicalize(root_path).ok()?;
    let candidate = match agent {
        AgentKind::Claude => {
            dawsha_agents::claude::session_id(&format!("{id}.jsonl"))?;
            root.join(dawsha_agents::claude::project_slug(folder))
                .join(format!("{id}.jsonl"))
        }
        AgentKind::Codex => find_codex_parent_log(&root, &root, id, 4)?,
    };
    let resolved = std::fs::canonicalize(candidate).ok()?;
    (resolved.starts_with(&root) && resolved.is_file()).then_some(resolved)
}

#[cfg(windows)]
fn find_codex_parent_log(
    root: &Path,
    folder: &Path,
    id: &str,
    depth: usize,
) -> Option<std::path::PathBuf> {
    if depth == 0 {
        return None;
    }
    for entry in std::fs::read_dir(folder).ok()?.filter_map(Result::ok) {
        let resolved = std::fs::canonicalize(entry.path()).ok()?;
        if !resolved.starts_with(root) {
            continue;
        }
        if resolved.is_dir() {
            if let Some(found) = find_codex_parent_log(root, &resolved, id, depth - 1) {
                return Some(found);
            }
        } else if resolved
            .file_name()
            .and_then(|name| name.to_str())
            .and_then(dawsha_agents::codex::rollout_id)
            .as_deref()
            == Some(id)
        {
            return Some(resolved);
        }
    }
    None
}

#[cfg(windows)]
fn discover_links(
    homes: &SessionHomes,
    snapshot: &ProcessSnapshot,
    candidates: &[SessionCandidate],
    links: &mut LinkFile,
) {
    let processes = process_records(snapshot);
    let mut matched = match_sessions(&processes, candidates);
    if let Some(pid_root) = homes
        .claude_projects
        .parent()
        .map(|parent| parent.join("sessions"))
    {
        for process in processes
            .iter()
            .filter(|process| process.agent == AgentKind::Claude)
        {
            let pid_path = pid_root.join(format!("{}.json", process.pid));
            let Some(id) = dawsha_agents::workers::claude_session_file_id(&pid_path, &pid_root)
            else {
                continue;
            };
            if let Some(candidate) = candidates
                .iter()
                .find(|candidate| candidate.agent == AgentKind::Claude && candidate.id == id)
            {
                matched.retain(|(pid, _)| *pid != process.pid);
                matched.push((process.pid, candidate.clone()));
            }
        }
    }
    for (pid, candidate) in matched {
        let Some(process) = processes.iter().find(|process| process.pid == pid) else {
            continue;
        };
        let Some((parent_agent, parent_id)) = parent_for(process, snapshot, &candidate.id) else {
            continue;
        };
        let Some(started_at_ms) = candidate
            .started
            .duration_since(UNIX_EPOCH)
            .ok()
            .and_then(|at| i64::try_from(at.as_millis()).ok())
        else {
            continue;
        };
        if let Some(link) = LinkRecord::new(
            candidate.agent,
            &candidate.id,
            parent_agent,
            &parent_id,
            started_at_ms,
        ) {
            links.push(link);
        }
    }
}

#[cfg(windows)]
fn process_records(snapshot: &ProcessSnapshot) -> Vec<ProcessRecord> {
    snapshot
        .workers
        .iter()
        .map(|worker| {
            let agent = from_native(worker.agent);
            let args = match agent {
                AgentKind::Claude => vec!["claude.exe".into(), "--print".into()],
                AgentKind::Codex => vec!["codex.exe".into(), "exec".into()],
            };
            ProcessRecord::new(worker.pid, agent, args)
                .with_parent(worker.parent_pid)
                .with_ids(worker.claude_id.as_deref(), worker.codex_id.as_deref())
                .with_location(worker.cwd.clone(), worker.started_at)
        })
        .collect()
}

#[cfg(windows)]
fn parent_for(
    worker: &ProcessRecord,
    snapshot: &ProcessSnapshot,
    own_id: &str,
) -> Option<(AgentKind, String)> {
    let mut selected = None;
    let mut pid = worker.parent_pid;
    for _ in 0..32 {
        if pid == 0 || pid == worker.pid {
            break;
        }
        let Some(ancestor) = snapshot.ancestors.iter().find(|entry| entry.pid == pid) else {
            break;
        };
        if let Some(agent) = ancestor.agent.map(from_native) {
            selected = Some(agent);
            break;
        }
        pid = ancestor.parent_pid;
    }
    let options = [
        (AgentKind::Claude, worker.claude_id.as_deref()),
        (AgentKind::Codex, worker.codex_id.as_deref()),
    ]
    .into_iter()
    .filter_map(|(agent, id)| id.filter(|id| *id != own_id).map(|id| (agent, id)))
    .filter(|(_, id)| {
        !id.is_empty()
            && id.len() <= 128
            && id
                .chars()
                .all(|ch| ch.is_ascii_alphanumeric() || ch == '_' || ch == '-')
    })
    .collect::<Vec<_>>();
    if options.len() == 1 {
        return Some((options[0].0, options[0].1.to_string()));
    }
    let preferred = selected.unwrap_or(match worker.agent {
        AgentKind::Claude => AgentKind::Codex,
        AgentKind::Codex => AgentKind::Claude,
    });
    options
        .into_iter()
        .find(|(agent, _)| *agent == preferred)
        .map(|(agent, id)| (agent, id.to_string()))
}

#[cfg(windows)]
fn rows_for_session(
    homes: &SessionHomes,
    links: &LinkFile,
    snapshot: &ProcessSnapshot,
    candidates: &[SessionCandidate],
    focused_agent: &str,
    focused_id: &str,
) -> Result<Vec<WorkerRow>, String> {
    let Some(parent_agent) = parse_agent(focused_agent) else {
        return Ok(Vec::new());
    };
    let live_ids = match_sessions(&process_records(snapshot), candidates)
        .into_iter()
        .map(|(_, candidate)| candidate.id)
        .collect::<std::collections::HashSet<_>>();
    let mut rows = Vec::new();
    for link in links
        .records()
        .iter()
        .filter(|link| link.parent_agent == parent_agent && link.parent_id == focused_id)
    {
        let session = candidates
            .iter()
            .find(|entry| entry.agent == link.child_agent && entry.id == link.child_id)
            .cloned()
            .or_else(|| {
                dawsha_agents::workers::find_session_log(
                    link.child_agent,
                    &link.child_id,
                    &homes.claude_projects,
                    &homes.codex.join("sessions"),
                )
            });
        let Some(session) = session else { continue };
        let text = read_worker_text(&session.path)?;
        let alive = live_ids.contains(&link.child_id);
        let started = session
            .started
            .duration_since(UNIX_EPOCH)
            .ok()
            .and_then(|at| i64::try_from(at.as_millis()).ok())
            .ok_or_else(|| "A worker start time could not be read.".to_string())?;
        rows.push(parse_worker_log(
            link.child_agent,
            &link.child_id,
            &session.cwd,
            started,
            &text,
            alive,
        ));
    }
    rows.sort_by_key(|row| row.started_at_ms);
    let original = rows
        .iter()
        .map(|row| (row.agent, row.title.clone()))
        .collect::<Vec<_>>();
    for index in 0..rows.len() {
        let repeated = original
            .iter()
            .filter(|(agent, title)| *agent == rows[index].agent && title == &rows[index].title)
            .count()
            > 1;
        if !repeated {
            continue;
        }
        let clock = chrono::DateTime::from_timestamp_millis(rows[index].started_at_ms)
            .map(|at| at.format("%H:%M").to_string())
            .unwrap_or_else(|| (index + 1).to_string());
        let same_clock_before = rows[..index]
            .iter()
            .filter(|row| {
                row.agent == rows[index].agent
                    && row.title == original[index].1
                    && chrono::DateTime::from_timestamp_millis(row.started_at_ms)
                        .is_some_and(|at| at.format("%H:%M").to_string() == clock)
            })
            .count();
        rows[index].title = if same_clock_before == 0 {
            format!("{} · {clock}", rows[index].title)
        } else {
            format!(
                "{} · {clock} · {}",
                rows[index].title,
                same_clock_before + 1
            )
        };
    }
    Ok(rows)
}

#[cfg(windows)]
fn parse_agent(agent: &str) -> Option<AgentKind> {
    match agent {
        "claude" => Some(AgentKind::Claude),
        "codex" => Some(AgentKind::Codex),
        _ => None,
    }
}

#[cfg(windows)]
fn from_native(agent: NativeAgent) -> AgentKind {
    match agent {
        NativeAgent::Claude => AgentKind::Claude,
        NativeAgent::Codex => AgentKind::Codex,
    }
}
