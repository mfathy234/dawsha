//! Formats CLI session results using the same scanner as the Resume picker.

use crate::app::ResumeEntry;
use dawsha_agents::scan::{self, Agent};
use dawsha_cli::Reply;
use std::path::Path;
use std::time::SystemTime;

/// Loads recent sessions for the selected registered folders.
pub(super) fn sessions_for(folders: &[String]) -> Vec<ResumeEntry> {
    let mut entries = Vec::new();
    for folder in folders {
        let Some(canonical) = Path::new(folder).canonicalize().ok() else {
            continue;
        };
        let project_folder = display_folder(&canonical);
        let mut sessions = Vec::new();
        if let Some(home) = scan::claude_projects_dir() {
            sessions.extend(scan::claude_sessions(&home, &project_folder, 20));
        }
        if let Some(home) = scan::codex_home() {
            sessions.extend(scan::codex_sessions(&home, &project_folder, 20));
        }
        if let Some(home) = scan::agy_home() {
            sessions.extend(scan::agy_sessions(&home, &project_folder, 20));
        }
        entries.extend(sessions.into_iter().map(|session| ResumeEntry {
            folder: project_folder.clone(),
            session,
        }));
    }
    entries.sort_by_key(|entry| std::cmp::Reverse(entry.session.modified));
    entries
}

/// Renders the Dawsha 1 compatible sessions table for registered folders.
pub(super) fn reply_for(mut sessions: Vec<ResumeEntry>) -> Reply {
    if sessions.is_empty() {
        return success("No earlier sessions found.");
    }
    sessions.truncate(50);
    let rows: Vec<Vec<String>> = sessions
        .iter()
        .map(|entry| {
            let session = &entry.session;
            let age = SystemTime::now()
                .duration_since(session.modified)
                .map_or(0, |duration| duration.as_secs());
            vec![
                agent_name(session.agent).into(),
                session.title.clone(),
                format!("{} ago", age_label(age)),
                session.id.chars().take(6).collect(),
            ]
        })
        .collect();
    success(table(&["AGENT", "TITLE", "LAST ACTIVE", "ID"], &rows))
}

/// Returns the Dawsha 1 CLI label for a scanner agent.
pub(super) fn agent_name(agent: Agent) -> &'static str {
    match agent {
        Agent::Claude => "claude",
        Agent::Codex => "codex",
        Agent::Agy => "agy",
    }
}

/// Returns the user-facing session label used by Resume.
pub(super) fn session_label(agent: Agent) -> &'static str {
    match agent {
        Agent::Claude => "Claude Code",
        Agent::Codex => "Codex",
        Agent::Agy => "Antigravity",
    }
}

/// Aligns table columns by Unicode character count.
pub(super) fn table(headers: &[&str], rows: &[Vec<String>]) -> String {
    let widths: Vec<usize> = headers
        .iter()
        .enumerate()
        .map(|(column, header)| {
            rows.iter()
                .filter_map(|row| row.get(column))
                .map(|cell| cell.chars().count())
                .fold(header.chars().count(), usize::max)
        })
        .collect();
    let line = |cells: &[String]| {
        cells
            .iter()
            .enumerate()
            .map(|(column, cell)| {
                if column + 1 == cells.len() {
                    cell.clone()
                } else {
                    format!("{cell:<width$}  ", width = widths[column])
                }
            })
            .collect::<String>()
            .trim_end()
            .to_string()
    };
    let header = headers
        .iter()
        .map(|value| (*value).to_string())
        .collect::<Vec<_>>();
    std::iter::once(line(&header))
        .chain(rows.iter().map(|row| line(row)))
        .collect::<Vec<_>>()
        .join("\n")
}

fn success(out: impl Into<String>) -> Reply {
    Reply {
        ok: true,
        exit: 0,
        out: out.into(),
    }
}

fn age_label(seconds: u64) -> String {
    if seconds < 60 {
        format!("{seconds}s")
    } else if seconds < 60 * 60 {
        format!("{}m", seconds / 60)
    } else if seconds < 48 * 60 * 60 {
        format!("{}h", seconds / (60 * 60))
    } else {
        format!("{}d", seconds / (24 * 60 * 60))
    }
}

fn display_folder(folder: &Path) -> String {
    let value = folder.to_string_lossy();
    if let Some(rest) = value.strip_prefix(r"\\?\UNC\") {
        format!(r"\\{rest}")
    } else if let Some(rest) = value.strip_prefix(r"\\?\") {
        rest.to_string()
    } else {
        value.into_owned()
    }
}
