//! Search and project filters over the dashboard's sessions and tickets.

use crate::work_dashboard::{aggregate_work, WorkItem, WorkReport};
use crate::work_tickets::WorkTicket;
use dawsha_agents::scan::Agent;

/// The agent's name as the Work page writes it.
pub fn agent_label(agent: Agent) -> &'static str {
    match agent {
        Agent::Claude => "Claude",
        Agent::Codex => "Codex",
        Agent::Agy => "Antigravity",
    }
}

/// Every word of the query must appear in one of the fields; a blank query matches everything.
fn matches(query: &str, fields: &[Option<&str>]) -> bool {
    let text = fields
        .iter()
        .flatten()
        .copied()
        .collect::<Vec<_>>()
        .join(" ")
        .to_lowercase();
    query
        .to_lowercase()
        .split_whitespace()
        .all(|word| text.contains(word))
}

/// The sessions of one project (or all) that match the query.
pub fn filter_work_items(
    items: &[WorkItem],
    query: &str,
    project_id: Option<&str>,
) -> Vec<WorkItem> {
    items
        .iter()
        .filter(|item| {
            project_id.is_none_or(|id| item.project_id == id)
                && matches(
                    query,
                    &[
                        Some(&item.title),
                        Some(&item.project),
                        item.branch.as_deref(),
                        item.ticket.as_deref(),
                        Some(agent_label(item.agent)),
                    ],
                )
        })
        .cloned()
        .collect()
}

/// Search after grouping so a matching session keeps the whole ticket; `note` gives the saved name and link of a ticket.
pub fn filter_work_tickets<'a>(
    tickets: &[WorkTicket],
    query: &str,
    project_id: Option<&str>,
    note: impl Fn(&str) -> Option<(&'a str, &'a str)>,
) -> Vec<WorkTicket> {
    tickets
        .iter()
        .filter(|ticket| {
            if project_id.is_some_and(|id| ticket.project_id != id) {
                return false;
            }
            let saved = note(&ticket.key);
            let mut fields = vec![
                Some(ticket.title.as_str()),
                saved.map(|(name, _)| name),
                saved.map(|(_, link)| link),
                Some(ticket.project.as_str()),
                ticket.branch.as_deref(),
                ticket.ticket.as_deref(),
            ];
            fields.extend(ticket.items.iter().map(|item| Some(item.title.as_str())));
            matches(query, &fields)
        })
        .cloned()
        .collect()
}

/// The report counted again over the filtered sessions.
pub fn filter_work_report(
    report: &WorkReport,
    query: &str,
    project_id: Option<&str>,
    now: i64,
) -> WorkReport {
    let items = filter_work_items(&report.items, query, project_id);
    aggregate_work(&items, report.period, now, report.start)
}

/// A project in the filter menu with the number of rows it has in the period.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ProjectOption {
    pub project_id: String,
    pub project: String,
    pub count: usize,
}

/// The projects of the rows `(id, name)`, by name.
pub fn work_project_options<'a>(
    rows: impl IntoIterator<Item = (&'a str, &'a str)>,
) -> Vec<ProjectOption> {
    let mut options: Vec<ProjectOption> = Vec::new();
    for (id, name) in rows {
        match options.iter_mut().find(|option| option.project_id == id) {
            Some(option) => option.count += 1,
            None => options.push(ProjectOption {
                project_id: id.to_string(),
                project: name.to_string(),
                count: 1,
            }),
        }
    }
    options.sort_by(|a, b| {
        (a.project.to_lowercase(), &a.project_id).cmp(&(b.project.to_lowercase(), &b.project_id))
    });
    options
}
