//! What the cost views show, read from the session logs off the window's thread.

use dawsha_timeline::log_tail::LogAgent;
use dawsha_usage::agent::{Agent, Project};
use dawsha_usage::ledger::{releases, sessions, RangeCost, Release, SessionUse, Tag};
use dawsha_usage::parse::UsageFile;
use dawsha_usage::scan::{usage_candidates, Homes};
use dawsha_usage::time::local_at;
use std::collections::HashMap;
use std::path::Path;
use std::time::Duration;

/// The most sessions listed.
const SESSIONS_MAX: usize = 60;
/// The released versions listed under the next one.
pub const RELEASES_SHOWN: usize = 4;
/// How far before the oldest tag is read when nothing marks where its release began.
const BEFORE_FIRST_MS: i64 = 90 * 24 * 3_600_000;
const GIT_TIMEOUT: Duration = Duration::from_secs(10);

/// One session of the list.
#[derive(Debug, Clone, PartialEq)]
pub struct SessionRow {
    pub title: String,
    /// The project's name, or `Other`.
    pub project: String,
    pub used: SessionUse,
}

/// The cost of the chosen range.
#[derive(Debug, Clone)]
pub struct CostData {
    pub range: RangeCost,
    pub sessions: Vec<SessionRow>,
    /// The sessions left off the list.
    pub more: usize,
}

/// The names of sessions, read from their logs.
fn titles(homes: &Homes, since: i64, wanted: &[SessionUse]) -> HashMap<String, String> {
    let ids: Vec<&str> = wanted
        .iter()
        .filter_map(|use_| use_.id.as_deref())
        .collect();
    let mut found = HashMap::new();
    for candidate in usage_candidates(homes, since) {
        if dawsha_usage::scan::is_helper_path(&candidate.path) {
            continue;
        }
        let Some(stem) = candidate.path.file_stem().and_then(|stem| stem.to_str()) else {
            continue;
        };
        let Some(id) = ids.iter().find(|id| stem.ends_with(*id)) else {
            continue;
        };
        let agent = match candidate.agent {
            Agent::Claude => LogAgent::Claude,
            Agent::Codex => LogAgent::Codex,
            Agent::Agy => continue,
        };
        let read = crate::session_title::read(agent, id, &candidate.path, candidate.size, |_| None);
        if let Some(topic) = read {
            found.insert((*id).to_string(), topic.title);
        }
    }
    found
}

fn project_name(id: Option<&str>, projects: &[Project]) -> String {
    id.and_then(|id| projects.iter().find(|project| project.id == id))
        .map_or_else(|| "Other".to_string(), |project| project.name.clone())
}

/// The sessions of a range with their names, the dearest first, and how many more there are.
pub fn session_rows(
    homes: &Homes,
    files: &[UsageFile],
    projects: &[Project],
    from: i64,
    to: i64,
) -> (Vec<SessionRow>, usize) {
    let mut used = sessions(files, projects, from, to);
    let more = used.len().saturating_sub(SESSIONS_MAX);
    used.truncate(SESSIONS_MAX);
    let titles = titles(homes, from, &used);
    let rows = used
        .into_iter()
        .map(|used| SessionRow {
            title: used
                .id
                .as_ref()
                .and_then(|id| titles.get(id).cloned())
                .unwrap_or_else(|| format!("{} session", used.agent.label())),
            project: project_name(used.project.as_deref(), projects),
            used,
        })
        .collect();
    (rows, more)
}

/// A version tag without its `v`: `v1.4.0` and `1.4.0` are both `1.4.0`; any other tag is not a version.
fn version(name: &str) -> Option<&str> {
    let bare = name.strip_prefix('v').unwrap_or(name);
    let mut parts = bare.split('.');
    let number = |part: &str| !part.is_empty() && part.bytes().all(|b| b.is_ascii_digit());
    (parts.next().is_some_and(number) && parts.next().is_some_and(number)).then_some(bare)
}

/// The version tags of what `for-each-ref` printed, newest first.
pub fn parse_tags(text: &str) -> Vec<Tag> {
    text.lines()
        .filter_map(|line| {
            let mut parts = line.splitn(3, '\t');
            let name = version(parts.next()?)?;
            let seconds: i64 = parts.next()?.parse().ok()?;
            Some(Tag {
                name: name.to_string(),
                at: seconds.saturating_mul(1000),
                words: parts.next().unwrap_or_default().to_string(),
            })
        })
        .collect()
}

fn git_text(folder: &Path, args: &[&str]) -> Result<String, String> {
    let output = dawsha_git::run_git(folder, args, GIT_TIMEOUT)?;
    if !output.status.success() {
        return Err("This project's tags could not be read with git.".to_string());
    }
    Ok(String::from_utf8_lossy(&output.stdout).into_owned())
}

/// The releases of one project: its tags, and what was used between them.
pub fn project_releases(
    service: &crate::usage_page::SharedService,
    homes: &Homes,
    projects: &[Project],
    id: &str,
    now: i64,
) -> Result<Vec<Release>, String> {
    let project = projects
        .iter()
        .find(|project| project.id == id)
        .ok_or("This project is no longer in Dawsha.")?;
    let folder = Path::new(&project.folder);
    let format = "--format=%(refname:short)%09%(creatordate:unix)%09%(contents:subject)";
    let listed = git_text(
        folder,
        &["for-each-ref", "--sort=-creatordate", format, "refs/tags"],
    )
    .map_err(|why| {
        if why.contains("not a git repository") {
            "This project has no Git history, so its cost cannot be split by release.".to_owned()
        } else {
            why
        }
    })?;
    let mut tags = parse_tags(&listed);
    tags.truncate(RELEASES_SHOWN + 1);
    let head = git_text(folder, &["log", "-1", "--format=%s"]).unwrap_or_default();
    let since = match tags.get(RELEASES_SHOWN) {
        Some(tag) => tag.at,
        None => tags
            .last()
            .map_or(now - BEFORE_FIRST_MS, |tag| tag.at - BEFORE_FIRST_MS),
    };
    let files = service
        .lock()
        .map_err(|_| "Could not read the usage history.".to_string())?
        .files(homes, since);
    Ok(releases(
        &files,
        projects,
        id,
        &tags,
        head.trim(),
        RELEASES_SHOWN,
    ))
}

/// "Thu 14:00".
pub fn day_and_time(at: i64) -> String {
    local_at(at).format("%a %H:%M").to_string()
}

/// "2 days early", "5 hours early".
pub fn early_words(early: i64) -> String {
    let hours = early / 3_600_000;
    match hours {
        48.. => format!("{} days early", (hours + 12) / 24),
        2.. => format!("{hours} hours early"),
        _ => "less than 2 hours early".to_string(),
    }
}
