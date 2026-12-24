//! The words and numbers behind Home's Day summary: active minutes by hour, time by project, the sentences and the
//! standup, as Dawsha 1 writes them. Pure.

use crate::home::span_text;
use dawsha_recap::work_dashboard::{active_ms, WorkItem};

const HOUR: i64 = 3_600_000;
const DAY: i64 = 24 * HOUR;
const SHARES_MAX: usize = 5;

/// Active minutes in each hour of the day that starts at `day_start`, cut at `now`.
pub fn hourly_minutes(items: &[WorkItem], day_start: i64, now: i64) -> [i64; 24] {
    std::array::from_fn(|hour| {
        let from = day_start + hour as i64 * HOUR;
        let to = (from + HOUR).min(now);
        if to <= from {
            return 0;
        }
        let ms: i64 = items.iter().map(|item| active_ms(item, from, to)).sum();
        // Parallel sessions overlap; an hour never shows more than its 60 minutes.
        ((ms + 30_000) / 60_000).min(60)
    })
}

/// Time per project, largest first; everything past the fourth folds into "Other".
pub fn project_shares<'a>(rows: impl IntoIterator<Item = (&'a str, i64)>) -> Vec<(String, i64)> {
    let mut totals: Vec<(String, i64)> = Vec::new();
    for (project, ms) in rows {
        match totals.iter_mut().find(|(name, _)| name == project) {
            Some((_, total)) => *total += ms,
            None => totals.push((project.to_string(), ms)),
        }
    }
    totals.retain(|(_, ms)| *ms > 0);
    totals.sort_by_key(|(_, ms)| std::cmp::Reverse(*ms));
    if totals.len() > SHARES_MAX {
        let rest = totals.split_off(SHARES_MAX - 1);
        totals.push(("Other".to_string(), rest.iter().map(|(_, ms)| ms).sum()));
    }
    totals
}

/// First and last active moments of the day.
pub fn day_bounds(items: &[WorkItem], day_start: i64, now: i64) -> Option<(i64, i64)> {
    items
        .iter()
        .filter_map(|item| {
            let first = item.started_at.max(day_start);
            let last = item.ended_at.min(now).min(day_start + DAY);
            (last > first).then_some((first, last))
        })
        .reduce(|all, one| (all.0.min(one.0), all.1.max(one.1)))
}

pub struct DayFacts {
    pub total_ms: i64,
    pub sessions: usize,
    pub projects: Vec<(String, i64)>,
    pub files: usize,
    pub added: u64,
    pub removed: u64,
    pub cost_usd: Option<f64>,
    pub bounds: Option<(String, String)>,
    pub needs: usize,
    pub working: usize,
}

pub fn many(count: usize, word: &str) -> String {
    format!("{count} {word}{}", if count == 1 { "" } else { "s" })
}

/// The day in a few plain sentences: what was done, where, and what is waiting.
pub fn sentences(day: &DayFacts) -> Vec<String> {
    if day.total_ms <= 0 && day.sessions == 0 {
        return vec![if day.working > 0 {
            format!(
                "{} working, nothing recorded yet today.",
                many(day.working, "session")
            )
        } else {
            "Nothing recorded yet today. Start a session and your day fills in here.".to_string()
        }];
    }
    let place = match day.projects.as_slice() {
        [] => String::new(),
        [(name, _)] => format!(" in {name}"),
        several => format!(" across {}", many(several.len(), "project")),
    };
    let mut lines = vec![format!(
        "You worked {}{place} over {}.",
        span_text(day.total_ms),
        many(day.sessions, "session")
    )];
    if day.projects.len() > 1 && day.total_ms > 0 {
        let (name, ms) = &day.projects[0];
        lines.push(format!(
            "Most of it went to {name} ({}%).",
            (ms * 100 + day.total_ms / 2) / day.total_ms
        ));
    }
    if day.files > 0 {
        lines.push(format!(
            "You committed {}, +{} −{} lines.",
            many(day.files, "file"),
            day.added,
            day.removed
        ));
    }
    if let Some((first, last)) = &day.bounds {
        lines.push(format!("Started at {first}, last active at {last}."));
    }
    if let Some(cost) = day.cost_usd.filter(|cost| *cost > 0.0) {
        lines.push(format!("Agents cost ${cost:.2} so far."));
    }
    if day.needs > 0 {
        let verb = if day.needs == 1 { "is" } else { "are" };
        lines.push(format!(
            "{} {verb} waiting on you.",
            many(day.needs, "session")
        ));
    }
    lines
}

/// A standup in the usual three parts, ready to paste into a chat.
pub fn standup(
    yesterday: &[(String, String, i64)],
    today: &[(String, String, i64)],
    notes: &str,
    needs: usize,
) -> String {
    let list = |rows: &[(String, String, i64)]| {
        if rows.is_empty() {
            return "- Nothing recorded".to_string();
        }
        rows.iter()
            .take(8)
            .map(|(title, project, ms)| format!("- {title} ({project}, {})", span_text(*ms)))
            .collect::<Vec<_>>()
            .join("\n")
    };
    let notes = notes
        .lines()
        .map(str::trim)
        .filter(|line| !line.is_empty())
        .map(|line| {
            if line.starts_with('-') {
                line.to_string()
            } else {
                format!("- {line}")
            }
        })
        .collect::<Vec<_>>()
        .join("\n");
    let blockers = match (notes.is_empty(), needs) {
        (false, _) => notes,
        (true, 0) => "- None".to_string(),
        (true, needs) => format!("- {} waiting on me", many(needs, "session")),
    };
    format!(
        "Yesterday\n{}\n\nToday\n{}\n\nBlockers / notes\n{blockers}",
        list(yesterday),
        list(today)
    )
}

/// The key a day's note is kept under, such as "2026-12-23".
pub fn day_key(now_ms: i64) -> String {
    use chrono::TimeZone;
    chrono::Local
        .timestamp_millis_opt(now_ms)
        .single()
        .map_or_else(String::new, |at| at.format("%Y-%m-%d").to_string())
}
