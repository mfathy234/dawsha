//! The words of the Work page that are also copied: durations, period names and the standup summary.

use crate::work_dashboard::{active_ms, date_at, WorkItem, WorkPeriod, WorkReport, WorkType};
use crate::work_search::{filter_work_items, filter_work_tickets};
use crate::work_tickets::work_tickets;
use chrono::NaiveDate;
use std::collections::HashSet;

/// What the summary is made from besides the report.
#[derive(Debug, Clone, Copy)]
pub struct SummaryOptions<'a> {
    pub now: i64,
    pub period_label: &'a str,
    /// The Tickets tab leaves conversations out and searches tickets.
    pub tickets_tab: bool,
    pub query: &'a str,
    pub project_id: Option<&'a str>,
}

/// `0m`, `<1m`, `12m` or `1h 5m`, as the dashboard writes time.
pub fn work_duration(ms: i64) -> String {
    let minutes = ms.max(0) / 60_000;
    if ms > 0 && minutes == 0 {
        "<1m".to_string()
    } else if minutes < 60 {
        format!("{minutes}m")
    } else {
        format!("{}h {}m", minutes / 60, minutes % 60)
    }
}

/// The label of a work type.
pub fn type_label(kind: WorkType) -> &'static str {
    match kind {
        WorkType::Feature => "Feature",
        WorkType::Bug => "Bug",
        WorkType::Other => "Other change",
        WorkType::Conversation => "Conversation",
    }
}

fn short(date: NaiveDate) -> String {
    date.format("%b %-d").to_string()
}

/// "Thu, Oct 15", "Oct 5 – Oct 11" or "September 2026" for the period starting at `start` and ending before `end`.
pub fn range_label(period: WorkPeriod, start: i64, end: i64) -> String {
    match period {
        WorkPeriod::Today => date_at(start).format("%a, %b %-d").to_string(),
        WorkPeriod::Month => date_at(start).format("%B %Y").to_string(),
        WorkPeriod::Week => format!("{} – {}", short(date_at(start)), short(date_at(end - 1))),
    }
}

/// The period's name in the header: "Today", "Yesterday", or its dates; "…" while it is being read.
pub fn period_label(period: WorkPeriod, offset: i64, shown: Option<(i64, i64)>) -> String {
    if offset == 0 {
        return match period {
            WorkPeriod::Today => "Today",
            WorkPeriod::Week => "This week",
            WorkPeriod::Month => "This month",
        }
        .to_string();
    }
    let Some((start, end)) = shown else {
        return "…".to_string();
    };
    if period == WorkPeriod::Today && offset == -1 {
        return "Yesterday".to_string();
    }
    range_label(period, start, end)
}

fn count(n: usize, word: &str) -> String {
    format!("{n} {word}{}", if n == 1 { "" } else { "s" })
}

/// Standup text for the tab and filters shown; no transcript contents leave the view.
pub fn format_work_summary<'a>(
    report: &WorkReport,
    options: SummaryOptions<'_>,
    note: impl Fn(&str) -> Option<(&'a str, &'a str)>,
) -> String {
    let SummaryOptions {
        now,
        period_label,
        tickets_tab,
        query,
        project_id,
    } = options;
    let end = report.end.min(now);
    let items: Vec<WorkItem> = if tickets_tab {
        report.items.clone()
    } else {
        filter_work_items(&report.items, query, project_id)
    };
    let grouped = work_tickets(&items, report.start, end);
    let tickets = filter_work_tickets(
        &grouped,
        if tickets_tab { query } else { "" },
        project_id,
        &note,
    );
    let in_ticket: HashSet<&str> = tickets
        .iter()
        .flat_map(|ticket| ticket.items.iter().map(|item| item.id.as_str()))
        .collect();
    let conversations: Vec<&WorkItem> = if tickets_tab {
        Vec::new()
    } else {
        items
            .iter()
            .filter(|item| !in_ticket.contains(item.id.as_str()))
            .collect()
    };
    let shown: HashSet<&str> = tickets
        .iter()
        .map(|ticket| ticket.project_id.as_str())
        .chain(conversations.iter().map(|item| item.project_id.as_str()))
        .collect();
    let range = range_label(report.period, report.start, report.end);
    let suffix = if range == period_label {
        String::new()
    } else {
        format!(" ({period_label})")
    };
    let mut lines = vec![format!("Work · {range}{suffix}")];
    let mut total = 0;
    for project in report
        .projects
        .iter()
        .filter(|project| shown.contains(project.project_id.as_str()))
    {
        lines.push(String::new());
        lines.push(project.project.clone());
        for ticket in tickets
            .iter()
            .filter(|ticket| ticket.project_id == project.project_id)
        {
            let saved = note(&ticket.key);
            let name = saved
                .map(|(name, _)| name)
                .filter(|name| !name.is_empty())
                .unwrap_or(&ticket.title);
            let number = ticket
                .ticket
                .as_ref()
                .map(|t| format!(" {t}"))
                .unwrap_or_default();
            let branch = ticket
                .branch
                .as_ref()
                .filter(|b| !b.is_empty())
                .map(|b| format!(" ({b})"))
                .unwrap_or_default();
            let sessions = if ticket.items.len() > 1 {
                format!(" · {}", count(ticket.items.len(), "session"))
            } else {
                String::new()
            };
            lines.push(format!(
                "- {}{number} {name}{branch} · {}{sessions}",
                type_label(ticket.kind),
                work_duration(ticket.active_ms)
            ));
            if let Some((_, link)) = saved.filter(|(_, link)| !link.is_empty()) {
                lines.push(format!("  {link}"));
            }
            total += ticket.active_ms;
        }
        let chats: Vec<&&WorkItem> = conversations
            .iter()
            .filter(|item| item.project_id == project.project_id)
            .collect();
        if !chats.is_empty() {
            let time = chats
                .iter()
                .map(|item| active_ms(item, report.start, end))
                .sum::<i64>();
            total += time;
            lines.push(format!(
                "- {} · {}",
                count(chats.len(), "conversation"),
                work_duration(time)
            ));
        }
    }
    lines.push(String::new());
    lines.push(format!(
        "Total: {}, {} · {}",
        count(tickets.len(), "ticket"),
        count(conversations.len(), "conversation"),
        work_duration(total)
    ));
    lines.join("\n")
}
