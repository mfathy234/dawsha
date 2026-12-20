//! Groups the dashboard's sessions into tickets: the work on one branch of one project, however many sessions it took.

use crate::work_dashboard::{active_ms, classify_work, WorkItem, WorkType};
use std::collections::HashMap;

/// One ticket: every session on one branch of one project, or one session that changed something on a base branch.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct WorkTicket {
    pub key: String,
    pub title: String,
    pub ticket: Option<String>,
    pub branch: Option<String>,
    pub project_id: String,
    pub project: String,
    pub kind: WorkType,
    /// Most recent first.
    pub items: Vec<WorkItem>,
    pub active_ms: i64,
    pub last_at: i64,
}

/// Branches that hold everyone's work: a chat on one of them is not a ticket.
const BASE_BRANCHES: [&str; 8] = [
    "main",
    "master",
    "develop",
    "dev",
    "stage",
    "staging",
    "prod",
    "production",
];

fn is_base_branch(branch: &str) -> bool {
    let lower = branch.to_ascii_lowercase();
    lower == "release" || BASE_BRANCHES.contains(&lower.as_str())
}

fn ticket_key_of(item: &WorkItem) -> Option<String> {
    match item.branch.as_deref().filter(|branch| !branch.is_empty()) {
        Some(branch) if !is_base_branch(branch) => {
            Some(format!("branch:{}:{}", item.project_id, branch))
        }
        _ if item.kind == WorkType::Conversation => None,
        _ => Some(format!("item:{}", item.id)),
    }
}

fn ticket_of(key: String, group: &[&WorkItem], start: i64, end: i64) -> Option<WorkTicket> {
    let mut recent: Vec<&WorkItem> = group.to_vec();
    recent.sort_by_key(|item| std::cmp::Reverse(item.ended_at));
    let mut by_start: Vec<&WorkItem> = group.to_vec();
    by_start.sort_by_key(|item| item.started_at);
    let first = *by_start.first()?;
    let last_at = recent.first()?.ended_at;
    let strongest = group.iter().fold(WorkType::Conversation, |best, item| {
        if item.kind.weight() > best.weight() {
            item.kind
        } else {
            best
        }
    });
    let from_branch = classify_work(first.branch.as_deref(), &[]);
    let kind = match (strongest, from_branch) {
        (WorkType::Conversation, WorkType::Conversation) => WorkType::Other,
        (WorkType::Conversation, branch_kind) => branch_kind,
        (own, _) => own,
    };
    Some(WorkTicket {
        key,
        title: first.title.clone(),
        ticket: group.iter().find_map(|item| item.ticket.clone()),
        branch: first.branch.clone(),
        project_id: first.project_id.clone(),
        project: first.project.clone(),
        kind,
        items: recent.into_iter().cloned().collect(),
        active_ms: group.iter().map(|item| active_ms(item, start, end)).sum(),
        last_at,
    })
}

/// Groups items into tickets, with active time inside `[start, end)`; the most recently active first.
pub fn work_tickets(items: &[WorkItem], start: i64, end: i64) -> Vec<WorkTicket> {
    let mut order: Vec<String> = Vec::new();
    let mut groups: HashMap<String, Vec<&WorkItem>> = HashMap::new();
    for item in items {
        let Some(key) = ticket_key_of(item) else {
            continue;
        };
        if !groups.contains_key(&key) {
            order.push(key.clone());
        }
        groups.entry(key).or_default().push(item);
    }
    let mut tickets: Vec<WorkTicket> = order
        .into_iter()
        .filter_map(|key| {
            let group = groups.remove(&key)?;
            ticket_of(key, &group, start, end)
        })
        .collect();
    tickets.sort_by_key(|ticket| std::cmp::Reverse(ticket.last_at));
    tickets
}
