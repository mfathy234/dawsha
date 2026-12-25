//! What a task or note can hold besides its words: its links, its limits and who may see it. Pure.

use crate::home_todos::HomeTodo;
use serde_json::{json, Value};

pub const TASKS_MAX: usize = 300;
pub const NOTES_MAX: usize = 200;
pub const TITLE_MAX: usize = 300;
pub const BODY_MAX: usize = 20_000;
pub const LINKS_MAX: usize = 8;
const ID_MAX: usize = 200;

/// What an item points at.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Link {
    /// A session: its conversation id, or `pane:<session>:<start>` while it has none.
    Session { id: String },
    /// A task of an orchestrator run.
    Task { run: String, task: String },
}

/// A link with the name and agent it had when last seen, for when what it points at is gone.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Linked {
    pub to: Link,
    pub name: String,
    pub agent: String,
}

pub fn parse_links(value: Option<&Value>) -> Vec<Linked> {
    let mut links: Vec<Linked> = Vec::new();
    for item in value.and_then(Value::as_array).into_iter().flatten() {
        let text = |key: &str| {
            item.get(key)
                .and_then(Value::as_str)
                .unwrap_or_default()
                .chars()
                .take(ID_MAX)
                .collect::<String>()
        };
        let (session, run, task) = (text("session"), text("run"), text("task"));
        let to = if !session.is_empty() {
            Link::Session { id: session }
        } else if !run.is_empty() && !task.is_empty() {
            Link::Task { run, task }
        } else {
            continue;
        };
        if links.len() < LINKS_MAX && !links.iter().any(|seen| seen.to == to) {
            links.push(Linked {
                to,
                name: text("name"),
                agent: text("agent"),
            });
        }
    }
    links
}

pub fn links_value(links: &[Linked]) -> Value {
    Value::Array(
        links
            .iter()
            .map(|link| match &link.to {
                Link::Session { id } => {
                    json!({ "session": id, "name": link.name, "agent": link.agent })
                }
                Link::Task { run, task } => {
                    json!({ "run": run, "task": task, "name": link.name, "agent": link.agent })
                }
            })
            .collect(),
    )
}

/// A title as one line, or None when it is blank.
pub fn clean_title(text: &str) -> Option<String> {
    let line: String = text
        .chars()
        .map(|c| if c.is_control() { ' ' } else { c })
        .collect();
    let line: String = line.trim().chars().take(TITLE_MAX).collect();
    (!line.is_empty()).then_some(line)
}

/// A body without terminal control characters.
pub fn clean_body(text: &str) -> String {
    text.chars()
        .filter(|c| !c.is_control() || matches!(c, '\n' | '\t'))
        .take(BODY_MAX)
        .collect()
}

/// The list with `change` made to the item `id`; its changed time moves only when something changed.
pub fn changed(
    items: &[HomeTodo],
    id: &str,
    now: i64,
    change: impl Fn(&HomeTodo) -> HomeTodo,
) -> Vec<HomeTodo> {
    items
        .iter()
        .map(|item| {
            if item.id != id {
                return item.clone();
            }
            let next = change(item);
            if next == *item {
                next
            } else {
                HomeTodo {
                    changed_at: now,
                    ..next
                }
            }
        })
        .collect()
}

/// The item with `link` added once.
pub fn linked(item: &HomeTodo, link: Linked) -> HomeTodo {
    let held = item.links.iter().any(|seen| seen.to == link.to);
    let mut links = item.links.clone();
    if !held && links.len() < LINKS_MAX {
        links.push(link);
    }
    HomeTodo {
        links,
        ..item.clone()
    }
}

pub fn unlinked(item: &HomeTodo, link: &Link) -> HomeTodo {
    HomeTodo {
        links: item
            .links
            .iter()
            .filter(|seen| seen.to != *link)
            .cloned()
            .collect(),
        ..item.clone()
    }
}

/// Whether an agent of the project at `folder` may see the item: its own project or general, and never a hidden one.
pub fn visible_to(item: &HomeTodo, folder: &str) -> bool {
    !item.hidden
        && item
            .project
            .as_deref()
            .is_none_or(|project| crate::recent::same(project, folder))
}
