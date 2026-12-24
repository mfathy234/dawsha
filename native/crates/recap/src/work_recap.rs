//! Today's recap: the git changes each session made, read from the user's own commits, summed so that a commit two sessions share counts once.

use crate::format::{format_duration, format_usd};
use crate::work_dashboard::{active_ms, WorkItem, WorkReport};
use dawsha_agents::scan::Agent;
use std::collections::{HashMap, HashSet};

/// What a session changed in git while it worked: distinct files, and lines added and removed.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct RecapChange {
    pub files: usize,
    pub added: u64,
    pub removed: u64,
    /// Each commit behind the counts, so sessions that share a commit are not counted twice in the totals.
    pub commits: Option<Vec<RecapCommit>>,
}

/// One commit: the files it touched and the lines it added and removed.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct RecapCommit {
    pub hash: String,
    pub paths: Vec<String>,
    pub added: u64,
    pub removed: u64,
}

/// Today's report plus the git change counts read for each session in it, keyed by item id.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct WorkRecapData {
    pub report: WorkReport,
    pub changes: HashMap<String, RecapChange>,
}

/// One session in the recap.
#[derive(Debug, Clone, PartialEq)]
pub struct RecapRow {
    pub id: String,
    pub agent: Agent,
    pub title: String,
    pub project: String,
    pub active_ms: i64,
    pub files: usize,
    pub added: u64,
    pub removed: u64,
    pub cost_usd: Option<f64>,
}

/// The recap: the sessions that were active today, longest first, with the totals under them.
#[derive(Debug, Clone, PartialEq)]
pub struct TodayRecap {
    pub rows: Vec<RecapRow>,
    pub total_ms: i64,
    pub total_files: usize,
    pub total_added: u64,
    pub total_removed: u64,
    pub total_cost_usd: Option<f64>,
}

static NONE: RecapChange = RecapChange {
    files: 0,
    added: 0,
    removed: 0,
    commits: None,
};

/// One `--numstat` line: added, removed, and the path. A binary file shows `-` and counts as zero lines.
fn numstat_line(line: &str) -> Option<(u64, u64, &str)> {
    let mut parts = line.splitn(3, '\t');
    let added = count_field(parts.next()?)?;
    let removed = count_field(parts.next()?)?;
    let path = parts.next().filter(|path| !path.is_empty())?;
    Some((added, removed, path))
}

fn count_field(text: &str) -> Option<u64> {
    if text == "-" {
        return Some(0);
    }
    if text.is_empty() || !text.bytes().all(|b| b.is_ascii_digit()) {
        return None;
    }
    text.parse().ok()
}

fn is_hash(line: &str) -> bool {
    (40..=64).contains(&line.len()) && line.bytes().all(|b| matches!(b, b'0'..=b'9' | b'a'..=b'f'))
}

fn lines_of(text: &str) -> impl Iterator<Item = &str> {
    text.split('\n')
        .map(|raw| raw.strip_suffix('\r').unwrap_or(raw))
}

/// Sums `git log --numstat` output: files are counted once however many commits touched them.
pub fn parse_numstat(text: &str) -> RecapChange {
    let mut paths: HashSet<&str> = HashSet::new();
    let mut added: u64 = 0;
    let mut removed: u64 = 0;
    for line in lines_of(text) {
        if let Some((plus, minus, path)) = numstat_line(line) {
            paths.insert(path);
            added = added.saturating_add(plus);
            removed = removed.saturating_add(minus);
        }
    }
    RecapChange {
        files: paths.len(),
        added,
        removed,
        commits: None,
    }
}

/// Reads `git log --numstat --format=%H`: the same totals as `parse_numstat`, plus what each commit changed.
pub fn parse_commit_numstat(text: &str) -> RecapChange {
    let mut commits: Vec<RecapCommit> = Vec::new();
    for line in lines_of(text) {
        if is_hash(line) {
            commits.push(RecapCommit {
                hash: line.to_string(),
                paths: Vec::new(),
                added: 0,
                removed: 0,
            });
            continue;
        }
        let Some((plus, minus, path)) = numstat_line(line) else {
            continue;
        };
        let Some(current) = commits.last_mut() else {
            continue;
        };
        current.paths.push(path.to_string());
        current.added = current.added.saturating_add(plus);
        current.removed = current.removed.saturating_add(minus);
    }
    RecapChange {
        commits: Some(commits),
        ..parse_numstat(text)
    }
}

/// Totals over every row, counting a commit once however many sessions saw it.
fn sum_changes(changes: &[&RecapChange]) -> (usize, u64, u64) {
    let mut seen: HashSet<&str> = HashSet::new();
    let mut paths: HashSet<&str> = HashSet::new();
    let mut files = 0;
    let mut added: u64 = 0;
    let mut removed: u64 = 0;
    for change in changes {
        let Some(commits) = &change.commits else {
            files += change.files;
            added = added.saturating_add(change.added);
            removed = removed.saturating_add(change.removed);
            continue;
        };
        for commit in commits {
            if !seen.insert(commit.hash.as_str()) {
                continue;
            }
            paths.extend(commit.paths.iter().map(String::as_str));
            added = added.saturating_add(commit.added);
            removed = removed.saturating_add(commit.removed);
        }
    }
    (files + paths.len(), added, removed)
}

/// One row for each session that was active in the window, the longest first, with the totals under them.
pub fn build_today_recap(
    data: Option<&WorkRecapData>,
    now: i64,
    cost_of: impl Fn(&WorkItem) -> Option<f64>,
) -> TodayRecap {
    let Some(data) = data else {
        return TodayRecap {
            rows: Vec::new(),
            total_ms: 0,
            total_files: 0,
            total_added: 0,
            total_removed: 0,
            total_cost_usd: None,
        };
    };
    let end = data.report.end.min(now);
    let mut rows: Vec<RecapRow> = data
        .report
        .items
        .iter()
        .map(|item| {
            let change = data.changes.get(&item.id).unwrap_or(&NONE);
            RecapRow {
                id: item.id.clone(),
                agent: item.agent,
                title: item.title.clone(),
                project: item.project.clone(),
                active_ms: active_ms(item, data.report.start, end),
                files: change.files,
                added: change.added,
                removed: change.removed,
                cost_usd: cost_of(item),
            }
        })
        .filter(|row| row.active_ms > 0)
        .collect();
    rows.sort_by(|a, b| b.active_ms.cmp(&a.active_ms).then_with(|| a.id.cmp(&b.id)));
    let picked: Vec<&RecapChange> = rows
        .iter()
        .map(|row| data.changes.get(&row.id).unwrap_or(&NONE))
        .collect();
    let (total_files, total_added, total_removed) = sum_changes(&picked);
    let costs: Vec<f64> = rows
        .iter()
        .filter_map(|row| row.cost_usd)
        .filter(|cost| *cost > 0.0)
        .collect();
    TodayRecap {
        total_ms: rows.iter().map(|row| row.active_ms).sum(),
        total_files,
        total_added,
        total_removed,
        total_cost_usd: if costs.is_empty() {
            None
        } else {
            Some(costs.iter().sum())
        },
        rows,
    }
}

fn files_text(files: usize) -> String {
    format!("{files} file{}", if files == 1 { "" } else { "s" })
}

/// `Today: Fixed the restore bug in Platforms (40m, 3 files). Total 40m, 3 files, $1.20.`, or a line saying there is nothing yet.
pub fn format_recap_text(recap: &TodayRecap) -> String {
    if recap.rows.is_empty() {
        return "Today: nothing yet.".to_string();
    }
    let parts: Vec<String> = recap
        .rows
        .iter()
        .map(|row| {
            let mut facts = vec![format_duration(row.active_ms)];
            if row.files > 0 {
                facts.push(files_text(row.files));
            }
            format!("{} in {} ({})", row.title, row.project, facts.join(", "))
        })
        .collect();
    let mut total = vec![format_duration(recap.total_ms)];
    if recap.total_files > 0 {
        total.push(files_text(recap.total_files));
    }
    if let Some(cost) = recap.total_cost_usd {
        total.push(format_usd(cost));
    }
    format!("Today: {}. Total {}.", parts.join(", "), total.join(", "))
}
