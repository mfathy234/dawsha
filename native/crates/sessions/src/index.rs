//! The session index: reads each candidate file and turns it into a listed session, then lists them for a query.

use crate::agy_detail::agy_detail;
use crate::candidates::{gather, Candidate, MAX_SCANNED};
use crate::codex_detail::codex_detail;
use crate::content::content_match;
use crate::detail::{claude_detail, model_label, SessionDetail};
use crate::evidence::session_evidence;
use crate::model::{agent_name, Project, ResumeQuery, ResumeSession, SessionHomes, SessionSource};
use crate::resume::{matches_query, RESUME_LIMIT};
use crate::sample::{sample, Sample};
use dawsha_agents::claude::{tidy, title_info};
use dawsha_agents::codex::parse_meta;
use dawsha_agents::scan::Agent;
use dawsha_timeline::transcript::parse_time;
use serde_json::Value;
use std::collections::{HashMap, HashSet};

/// The head and tail of a Claude transcript read for its title, in characters.
const TITLE_HEAD_CHARS: usize = 96 * 1024;
const TITLE_TAIL_CHARS: usize = 48 * 1024;
/// The longest title a Codex session takes from its first prompt.
const PROMPT_TITLE_CHARS: usize = 80;

/// Every known session of the chosen projects and agent, newest first, each with the log file it lives in.
/// With `since`, every session changed since then is listed; without it, the newest ones up to the query's limit.
pub fn list_session_sources(
    projects: &[Project],
    query: &ResumeQuery,
    homes: &SessionHomes,
    since: Option<i64>,
) -> Vec<SessionSource> {
    let gathered = gather(projects, query, homes, since);
    let limit = query.limit.unwrap_or(if since.is_none() {
        MAX_SCANNED
    } else {
        usize::MAX
    });
    let mut out: Vec<SessionSource> = Vec::new();
    let mut seen: HashSet<(&'static str, String)> = HashSet::new();
    for candidate in &gathered.candidates {
        if out.len() >= limit {
            break;
        }
        let Some(session) = enrich(candidate, &gathered.names) else {
            continue;
        };
        if !seen.insert((agent_name(session.agent), session.id.clone())) {
            continue;
        }
        out.push(SessionSource {
            session,
            path: candidate.path.clone(),
        });
    }
    out
}

/// The sessions a resume list shows for a query: the newest up to the limit, filtered by its text when there is one.
pub fn list_all_sessions(
    projects: &[Project],
    query: &ResumeQuery,
    homes: &SessionHomes,
) -> Vec<ResumeSession> {
    let gathered = gather(projects, query, homes, None);
    let limit = query.limit.unwrap_or(RESUME_LIMIT);
    let text = query.query.as_deref().filter(|q| !q.is_empty());
    let mut sessions: Vec<ResumeSession> = Vec::new();
    let mut seen: HashSet<(&'static str, String)> = HashSet::new();
    for candidate in &gathered.candidates {
        if sessions.len() >= limit {
            break;
        }
        let Some(mut session) = enrich(candidate, &gathered.names) else {
            continue;
        };
        if seen.contains(&(agent_name(session.agent), session.id.clone())) {
            continue;
        }
        if let Some(needle) = text {
            if !passes_text(
                &mut session,
                candidate,
                &gathered.scope,
                needle,
                query.search_content,
            ) {
                continue;
            }
        }
        seen.insert((agent_name(session.agent), session.id.clone()));
        sessions.push(session);
    }
    sessions
}

fn passes_text(
    session: &mut ResumeSession,
    candidate: &Candidate,
    scope: &[Project],
    needle: &str,
    search_content: bool,
) -> bool {
    let project_name = scope
        .iter()
        .rev()
        .find(|p| p.id == session.project_id)
        .map_or("", |p| p.name.as_str());
    if matches_query(session, project_name, needle) {
        return true;
    }
    if search_content {
        if let Ok(read) = sample(&candidate.path, candidate.size) {
            session.match_excerpt = content_match(candidate.agent, &read.text, needle);
        }
    }
    session.match_excerpt.is_some()
}

pub(crate) fn enrich(
    candidate: &Candidate,
    names: &HashMap<String, String>,
) -> Option<ResumeSession> {
    let read = sample(&candidate.path, candidate.size).ok()?;
    match candidate.agent {
        Agent::Claude => enrich_claude(candidate, &read),
        Agent::Codex => enrich_codex(candidate, &read, names),
        Agent::Agy => enrich_agy(candidate, &read),
    }
}

fn enrich_claude(candidate: &Candidate, read: &Sample) -> Option<ResumeSession> {
    let total = read.text.chars().count();
    let head: String = read.text.chars().take(TITLE_HEAD_CHARS).collect();
    let tail: String = read
        .text
        .chars()
        .skip(total.saturating_sub(TITLE_TAIL_CHARS))
        .collect();
    let info = title_info(&head, &tail);
    let name = info.name.clone()?;
    let shown = tidy(&name);
    if shown.is_empty() {
        return None;
    }
    let id = candidate.id.clone()?;
    let title = if info.name_source == Some("user") {
        name
    } else {
        shown
    };
    let mut session = build(
        candidate,
        id,
        title,
        claude_detail(&read.text, read.scale),
        &read.text,
    );
    session.name_source = info.name_source.map(str::to_string);
    if let Some(prompt) = info.first_prompt {
        session.first_prompt = Some(prompt);
    }
    Some(session)
}

fn enrich_codex(
    candidate: &Candidate,
    read: &Sample,
    names: &HashMap<String, String>,
) -> Option<ResumeSession> {
    let first = read.text.split('\n').next()?;
    let meta = parse_meta(first)?;
    if meta.subagent {
        return None;
    }
    let started = serde_json::from_str::<Value>(first)
        .ok()?
        .get("payload")?
        .get("timestamp")?
        .as_str()
        .and_then(parse_time)?;
    let mut detail = codex_detail(&read.text, read.scale, true);
    detail.started_at = Some(started);
    let title = names
        .get(&meta.session_id)
        .cloned()
        .or_else(|| {
            detail
                .first_prompt
                .as_ref()
                .map(|p| p.chars().take(PROMPT_TITLE_CHARS).collect())
        })
        .unwrap_or_else(|| "Codex session".to_string());
    Some(build(candidate, meta.session_id, title, detail, &read.text))
}

fn enrich_agy(candidate: &Candidate, read: &Sample) -> Option<ResumeSession> {
    let detail = agy_detail(&read.text, read.scale);
    let id = candidate.id.clone()?;
    let first = detail.first_prompt.clone().filter(|p| !p.is_empty())?;
    let title: String = first
        .split_whitespace()
        .collect::<Vec<_>>()
        .join(" ")
        .chars()
        .take(PROMPT_TITLE_CHARS)
        .collect();
    Some(build(candidate, id, title, detail, &read.text))
}

fn build(
    candidate: &Candidate,
    id: String,
    title: String,
    detail: SessionDetail,
    text: &str,
) -> ResumeSession {
    let evidence = session_evidence(candidate.agent, text);
    ResumeSession {
        agent: candidate.agent,
        id,
        title,
        project_id: candidate.project_id.clone(),
        modified_at: candidate.modified_at,
        started_at: evidence
            .started_at
            .or(detail.started_at)
            .unwrap_or(candidate.modified_at),
        last_activity_at: evidence.ended_at.unwrap_or(candidate.modified_at),
        active_spans: evidence.spans,
        work_branch: evidence.branch,
        message_count: detail.messages,
        model: model_label(candidate.agent, detail.model.as_deref()),
        first_prompt: detail.first_prompt,
        last_assistant: detail.last_assistant,
        match_excerpt: None,
        name_source: None,
    }
}
