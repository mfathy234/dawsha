//! The waiting list and its heading, made from what was measured.

use super::checks::Ran;
use super::hook_edit::{self, Change};
use super::hooks::{self, Totals};
use super::mcp::Starts;
use std::collections::HashMap;
use std::path::PathBuf;

/// A server is slow to start past this, on average.
const SLOW_START_MS: u64 = 3_000;
/// Waiting under this in all is not worth a row.
const LEAST_MS: u64 = 1_000;
const ROWS: usize = 6;

/// The span the page shows.
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq)]
pub enum Period {
    Now,
    #[default]
    Today,
    Week,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Source {
    Hook,
    Check,
    Server,
}

/// A button of a row, and what its dialog says.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Action {
    pub button: &'static str,
    pub question: String,
    pub says: String,
    pub folder: PathBuf,
    pub change: Change,
    /// What the row shows once it is done.
    pub done: &'static str,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Wait {
    /// Stays the same between reads, so a changed row keeps its Undo.
    pub key: String,
    pub source: Source,
    pub title: String,
    pub sub: String,
    /// Time spent waiting; None for something still running.
    pub ms: Option<u64>,
    pub actions: Vec<Action>,
}

#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct Waiting {
    pub heading: String,
    pub words: String,
    pub rows: Vec<Wait>,
}

/// A project as the report names it.
#[derive(Debug, Clone)]
pub struct Project {
    pub id: String,
    pub name: String,
    pub folder: String,
}

/// "41 min", "2h 30m", "14 s", "6.1 s".
pub fn duration(ms: u64) -> String {
    let seconds = ms / 1_000;
    match seconds {
        0..=9 => format!("{:.1} s", ms as f64 / 1_000.0),
        10..=59 => format!("{seconds} s"),
        60..=3_599 => format!("{} min", seconds / 60),
        _ => format!("{}h {:02}m", seconds / 3_600, seconds % 3_600 / 60),
    }
}

fn times(count: u64) -> String {
    if count == 1 {
        "once".into()
    } else {
        format!("{count} times")
    }
}

fn hook_rows(totals: &Totals, projects: &[Project]) -> Vec<Wait> {
    let mut rows = Vec::new();
    for ((id, hook), (runs, ms)) in &totals.hooks {
        if *ms < LEAST_MS {
            continue;
        }
        let project = projects.iter().find(|p| &p.id == id);
        let number = hooks::numbered(&hook.command);
        let name = number.map_or_else(
            || hooks::script_name(&hook.command),
            |number| format!("number {number}"),
        );
        let mut sub = format!("Ran {}, {} each", times(*runs), duration(ms / runs.max(&1)));
        if let Some(project) = project.filter(|_| projects.len() > 1) {
            sub = format!("{sub}, {}", project.name);
        }
        let mut actions = Vec::new();
        if let Some(project) = project {
            let folder = PathBuf::from(&project.folder);
            let files = hook_edit::defined_in(&folder, &hook.event, &hook.command);
            if !files.is_empty() {
                let file = files.join(" and ");
                if hook.event == "PostToolUse" {
                    actions.push(Action {
                        button: "Run at the end only",
                        question: format!("Run the {name} hook at the end only?"),
                        says: format!(
                            "In {file} of {} it moves from after each tool to when the agent finishes. A hook that needs to know which file was edited does not learn it there. A copy of the file is kept.",
                            project.name
                        ),
                        folder: folder.clone(),
                        change: Change::AtEnd {
                            command: hook.command.clone(),
                        },
                        done: "Runs at the end",
                    });
                } else {
                    actions.push(Action {
                        button: "Turn off here",
                        question: format!("Turn off the {name} hook in {}?", project.name),
                        says: format!(
                            "It is removed from {file} of this project. Other projects keep their hooks. A copy of the file is kept.",
                        ),
                        folder,
                        change: Change::TurnOff {
                            event: hook.event.clone(),
                            command: hook.command.clone(),
                        },
                        done: "Turned off here",
                    });
                }
            }
        }
        rows.push(Wait {
            key: format!("hook {id} {} {} {}", hook.event, hook.tool, hook.command),
            source: Source::Hook,
            title: format!(
                "Hook: {name} {}",
                hooks::when_words(&hook.event, &hook.tool)
            ),
            sub,
            ms: Some(*ms),
            actions,
        });
    }
    rows
}

fn check_rows(ran: &[Ran]) -> Vec<Wait> {
    let mut sums: HashMap<(&str, &str), (u64, u64)> = HashMap::new();
    for one in ran {
        let sum = sums.entry((&one.folder, &one.name)).or_default();
        sum.0 += 1;
        sum.1 += one.ms;
    }
    sums.into_iter()
        .filter(|(_, (_, ms))| *ms >= LEAST_MS)
        .map(|((folder, name), (runs, ms))| Wait {
            key: format!("check {folder} {name}"),
            source: Source::Check,
            title: format!("Checks: {name}"),
            sub: format!("Ran {}, {} each", times(runs), duration(ms / runs.max(1))),
            ms: Some(ms),
            actions: Vec::new(),
        })
        .collect()
}

fn server_rows(starts: &[Starts], projects: &[Project]) -> Vec<Wait> {
    let mut rows = Vec::new();
    for server in starts {
        let count = server.runs.len() as u64;
        let ms: u64 = server.runs.iter().map(|(_, ms)| ms).sum();
        if count == 0 || ms / count < SLOW_START_MS {
            continue;
        }
        let project = projects.iter().find(|p| p.id == server.project);
        let mut actions = Vec::new();
        let mut name = server.server.clone();
        if let Some(project) = project {
            let folder = PathBuf::from(&project.folder);
            if let Some(defined) = hook_edit::project_server(&folder, &server.server) {
                name.clone_from(&defined);
                actions.push(Action {
                    button: "Turn off here",
                    question: format!("Turn off {defined} in {}?", project.name),
                    says: "It is added to disabledMcpjsonServers in .claude/settings.local.json of this project. New sessions here do not start it. A copy of the file is kept.".into(),
                    folder,
                    change: Change::ServerOff { server: defined },
                    done: "Turned off here",
                });
            }
        }
        rows.push(Wait {
            key: format!("server {} {}", server.project, server.server),
            source: Source::Server,
            title: format!("MCP server: {name}"),
            sub: format!("Slow to start, {}, {}", duration(ms / count), times(count)),
            ms: Some(ms),
            actions,
        });
    }
    rows
}

/// The waiting list of a day or a week, longest first, with its heading.
pub fn waiting(
    period: Period,
    totals: &Totals,
    ran: &[Ran],
    starts: &[Starts],
    projects: &[Project],
) -> Waiting {
    let mut rows = hook_rows(totals, projects);
    rows.extend(check_rows(ran));
    rows.extend(server_rows(starts, projects));
    rows.sort_by(|a, b| b.ms.cmp(&a.ms).then_with(|| a.title.cmp(&b.title)));
    let span = if period == Period::Week {
        "this week"
    } else {
        "today"
    };
    let sum = |source: Source| -> u64 {
        rows.iter()
            .filter(|row| row.source == source)
            .filter_map(|row| row.ms)
            .sum()
    };
    let most = [
        (sum(Source::Hook), "Your hooks cost"),
        (sum(Source::Check), "Your checks cost"),
        (sum(Source::Server), "Starting MCP servers cost"),
    ]
    .into_iter()
    .max_by_key(|(ms, _)| *ms)
    .filter(|(ms, _)| *ms > 0);
    let heading = most.map_or_else(
        || format!("Nothing is slow {span}"),
        |(_, what)| format!("{what} the most time {span}"),
    );
    let words = if totals.worked_ms == 0 {
        if rows.is_empty() {
            "Nothing your sessions waited for took long enough to show.".into()
        } else {
            "What your sessions waited for, longest first.".into()
        }
    } else if totals.waited_ms < LEAST_MS {
        format!("Claude worked for {}.", duration(totals.worked_ms))
    } else {
        format!(
            "Claude worked for {}. {} of it was waiting for hooks.",
            duration(totals.worked_ms),
            duration(totals.waited_ms)
        )
    };
    rows.truncate(ROWS);
    Waiting {
        heading,
        words,
        rows,
    }
}

/// What is running and waited for this moment: the checks.
pub fn now(running: Vec<String>) -> Waiting {
    let heading = match running.len() {
        0 => "Nothing is waiting right now".into(),
        1 => "One check is running now".into(),
        count => format!("{count} checks are running now"),
    };
    let words = if running.is_empty() {
        "Hooks are measured once they end; Today shows them.".into()
    } else {
        "Their time is counted when they end.".into()
    };
    let rows = running
        .into_iter()
        .map(|name| Wait {
            key: format!("running {name}"),
            source: Source::Check,
            title: format!("Checks: {name}"),
            sub: "Running now".into(),
            ms: None,
            actions: Vec::new(),
        })
        .collect();
    Waiting {
        heading,
        words,
        rows,
    }
}
