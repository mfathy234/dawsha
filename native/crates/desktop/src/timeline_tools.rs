//! Searches saved agent timelines and exports the selected results from Files.

use dawsha_agents::scan::Agent;
use dawsha_sessions::{list_session_sources, Project, ResumeQuery, SessionHomes};
use dawsha_timeline::log_tail::LogAgent;
use dawsha_timeline::search::SearchHit;
use dawsha_timeline::session_timeline::parse_log_file;
use dawsha_timeline::timeline::TimelineFilter;
use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicBool, Ordering};

const TRANSCRIPT_MAX_BYTES: usize = 8 * 1024 * 1024;

/// One session with timeline matches.
#[derive(Debug, Clone, PartialEq)]
pub struct TimelineSearchGroup {
    /// Stable session id.
    pub id: String,
    /// Session title.
    pub title: String,
    /// Project folder for the session.
    pub folder: String,
    /// Session agent.
    pub agent: Agent,
    /// Source log path.
    pub path: PathBuf,
    /// First matching events.
    pub hits: Vec<SearchHit>,
    /// Total matching event count.
    pub total: usize,
}

/// The bounded result of searching saved timelines.
#[derive(Debug, Clone, PartialEq)]
pub struct TimelineSearchReport {
    /// Sessions with matches.
    pub groups: Vec<TimelineSearchGroup>,
    /// Session logs scanned.
    pub scanned: usize,
    /// Whether more matching sessions exist.
    pub more: bool,
}

fn log_agent(agent: Agent) -> LogAgent {
    match agent {
        Agent::Claude => LogAgent::Claude,
        Agent::Codex => LogAgent::Codex,
        Agent::Agy => LogAgent::Agy,
    }
}

/// Searches the bounded session index across the supplied project folders.
pub fn search_timelines(
    homes: &SessionHomes,
    projects: &[Project],
    query: &str,
    agent: Option<Agent>,
    filter: TimelineFilter,
) -> Result<TimelineSearchReport, String> {
    search_timelines_cancellable(
        homes,
        projects,
        query,
        agent,
        filter,
        &AtomicBool::new(false),
    )
}

/// Searches saved sessions until the supplied cancellation flag is raised.
pub fn search_timelines_cancellable(
    homes: &SessionHomes,
    projects: &[Project],
    query: &str,
    agent: Option<Agent>,
    filter: TimelineFilter,
    cancelled: &AtomicBool,
) -> Result<TimelineSearchReport, String> {
    let query: String = query.chars().take(200).collect();
    if query.trim().is_empty() {
        return Ok(TimelineSearchReport {
            groups: Vec::new(),
            scanned: 0,
            more: false,
        });
    }
    let sources = list_session_sources(
        projects,
        &ResumeQuery {
            agent,
            ..ResumeQuery::default()
        },
        homes,
        None,
    );
    let outcome = dawsha_timeline::run_timeline_search(
        &sources,
        |source| {
            let size = std::fs::metadata(&source.path).ok()?.len();
            parse_log_file(log_agent(source.session.agent), &source.path, size).ok()
        },
        &query,
        filter,
        || cancelled.load(Ordering::Relaxed),
        dawsha_timeline::search::SEARCH_MAX_GROUPS,
    );
    let groups = outcome
        .groups
        .into_iter()
        .map(|found| {
            let source = found.session;
            let folder = projects
                .iter()
                .find(|project| project.id == source.session.project_id)
                .map(|project| project.folder.clone())
                .unwrap_or_default();
            TimelineSearchGroup {
                id: source.session.id,
                title: source.session.title,
                folder,
                agent: source.session.agent,
                path: source.path,
                hits: found.hits,
                total: found.total,
            }
        })
        .collect();
    Ok(TimelineSearchReport {
        groups,
        scanned: outcome.scanned,
        more: outcome.more,
    })
}

/// Writes an export beneath the canonical directory selected by the save dialog.
pub fn write_export(target: &Path, text: &str) -> Result<(), String> {
    let parent = target
        .parent()
        .ok_or_else(|| "Choose a file inside the selected folder.".to_string())?
        .canonicalize()
        .map_err(|_| "The selected folder is no longer available.".to_string())?;
    let name = target
        .file_name()
        .ok_or_else(|| "Choose a file name for the export.".to_string())?;
    let confined = parent.join(name);
    if confined.exists() {
        let existing = confined
            .canonicalize()
            .map_err(|_| "The export target could not be checked.".to_string())?;
        if !existing.starts_with(&parent) || !existing.is_file() {
            return Err("The export target must be a file inside the selected folder.".to_string());
        }
    }
    std::fs::write(confined, text).map_err(|_| "The export could not be written.".to_string())
}

/// Renders the visible search groups as a Markdown export.
pub fn timeline_markdown(report: &TimelineSearchReport, query: &str) -> String {
    let mut output = format!("# Timeline search: {}\n\n", query.trim());
    for group in &report.groups {
        output.push_str(&format!("## {} — {}\n\n", group.title, group.folder));
        for hit in &group.hits {
            output.push_str(&format!("- {} ({:?}): {}\n", hit.at, hit.kind, hit.text));
        }
        output.push('\n');
    }
    output
}

/// Renders a session transcript using the same parser as the chat view.
pub fn transcript_markdown(group: &TimelineSearchGroup) -> Result<String, String> {
    let agent = match group.agent {
        Agent::Claude => "claude",
        Agent::Codex => "codex",
        Agent::Agy => "agy",
    };
    let turns = dawsha_chat::transcript::read_file(agent, &group.path, TRANSCRIPT_MAX_BYTES)
        .map_err(|_| "The session transcript could not be read.".to_string())?;
    let mut output = format!("# {} — {}\n\n", group.title, agent);
    for turn in turns {
        output.push_str(&format!("## {}\n\n{}\n\n", turn.role, turn.text));
    }
    Ok(output)
}

/// Renders a session transcript as a safely escaped HTML document.
pub fn transcript_html(group: &TimelineSearchGroup) -> Result<String, String> {
    let agent = match group.agent {
        Agent::Claude => "claude",
        Agent::Codex => "codex",
        Agent::Agy => "agy",
    };
    let turns = dawsha_chat::transcript::read_file(agent, &group.path, TRANSCRIPT_MAX_BYTES)
        .map_err(|_| "The session transcript could not be read.".to_string())?;
    let mut output = format!(
        "<!doctype html><html lang=\"en\"><head><meta charset=\"utf-8\"><title>{}</title></head><body><main><h1>{}</h1><p>{}</p>",
        html_escape(&group.title),
        html_escape(&group.title),
        html_escape(agent)
    );
    for turn in turns {
        output.push_str(&format!(
            "<section><h2>{}</h2><p>{}</p></section>",
            html_escape(&turn.role),
            html_escape(&turn.text)
        ));
    }
    output.push_str("</main></body></html>");
    Ok(output)
}

fn html_escape(text: &str) -> String {
    let mut escaped = String::with_capacity(text.len());
    for character in text.chars() {
        match character {
            '&' => escaped.push_str("&amp;"),
            '<' => escaped.push_str("&lt;"),
            '>' => escaped.push_str("&gt;"),
            '"' => escaped.push_str("&quot;"),
            '\'' => escaped.push_str("&#39;"),
            _ => escaped.push(character),
        }
    }
    escaped
}
