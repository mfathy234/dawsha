//! The names and states of a run and its tasks, the same on every screen, the sidebar, the tabs, the Mini window and the phone.

use dawsha_orchestrator::{Agent, Run, RunState, Task, TaskState};

/// The longest a goal or a task's name is drawn before it is cut; the whole text is in a tooltip.
pub const GOAL_SHOWN: usize = 160;
pub const NAME_SHOWN: usize = 56;
/// The most tasks a screen lists; a plan never has more.
pub const MAX_LISTED: usize = 40;

/// How a state is coloured. The word always says it too.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Look {
    Quiet,
    Working,
    Asks,
    Done,
    Failed,
}

/// A state as a chip: its word, its colour and whether it carries the live dot.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Badge {
    pub word: String,
    pub look: Look,
    pub dot: bool,
}

fn badge(word: impl Into<String>, look: Look) -> Badge {
    Badge {
        word: word.into(),
        look,
        dot: look == Look::Working,
    }
}

/// Cuts `text` to `max` characters with an ellipsis, on one line.
pub fn cut(text: &str, max: usize) -> String {
    let flat = text.split_whitespace().collect::<Vec<_>>().join(" ");
    if flat.chars().count() <= max {
        return flat;
    }
    let kept: String = flat.chars().take(max.saturating_sub(1)).collect();
    format!("{}…", kept.trim_end_matches([' ', ',', '.', ';', ':']))
}

/// The steps an agent wrote, a line each. Agents often write them in one go: "1. Open it. 2. Press
/// Pay. Expected: one stamp. Came: two." Text that has its own lines is left as it is.
pub fn step_lines(text: &str) -> String {
    if text.trim().contains('\n') {
        return text.to_owned();
    }
    let mut next = 2;
    let mut lines = String::new();
    for word in text.split_whitespace() {
        let step = word == format!("{next}.");
        next += u32::from(step);
        if step || matches!(word, "Expected:" | "Came:") {
            lines.push('\n');
        } else if !lines.is_empty() {
            lines.push(' ');
        }
        lines.push_str(word);
    }
    lines
}

/// [`cut`] that keeps the text's own lines.
pub fn cut_lines(text: &str, max: usize) -> String {
    let lines: Vec<String> = text
        .lines()
        .map(|line| cut(line, max))
        .filter(|line| !line.is_empty())
        .collect();
    cut_end(&lines.join("\n"), max)
}

pub fn run_badge(run: &Run) -> Badge {
    if run.asks_person().is_some() && run.is_open() {
        return badge("Asks you", Look::Asks);
    }
    match run.state {
        RunState::Planning => badge("Planning", Look::Working),
        RunState::NeedsApproval => badge("Your OK", Look::Asks),
        RunState::Scheduled => badge("Tonight", Look::Quiet),
        RunState::Working => badge("Working", Look::Working),
        RunState::Paused => badge("Paused", Look::Quiet),
        RunState::Done => badge("Done", Look::Done),
        RunState::Stopped => badge("Ended", Look::Quiet),
    }
}

/// What stands beside the Orchestrator's state in the sidebar.
pub fn run_sub(run: &Run) -> String {
    let (done, all) = run.progress();
    match run.state {
        RunState::Planning => String::new(),
        RunState::NeedsApproval | RunState::Scheduled => tasks_count(all, " planned"),
        _ if all == 0 => String::new(),
        _ => format!("{done} of {all} done"),
    }
}

fn tasks_count(count: usize, after: &str) -> String {
    let word = if count == 1 { "task" } else { "tasks" };
    format!("{count} {word}{after}")
}

/// The tab's name: "Orchestrator 1/6".
pub fn run_tab(run: &Run) -> String {
    let (done, all) = run.progress();
    if all == 0 {
        "Orchestrator".to_owned()
    } else {
        format!("Orchestrator {done}/{all}")
    }
}

/// The last task of a plan that waits for every other one, such as the review.
fn is_last(run: &Run, task: &Task) -> bool {
    run.tasks.len() > 2
        && run.tasks.last().is_some_and(|last| last.id == task.id)
        && task.needs.len() > 1
}

pub fn task_badge(run: &Run, task: &Task) -> Badge {
    match &task.state {
        TaskState::Waiting if run.state == RunState::NeedsApproval => badge("Planned", Look::Quiet),
        TaskState::Waiting if run.state == RunState::Scheduled => badge("Tonight", Look::Quiet),
        TaskState::Waiting if is_last(run, task) => badge("Last", Look::Quiet),
        TaskState::Waiting => badge("Waiting", Look::Quiet),
        TaskState::NeedsAnswer { .. } => badge("Your answer", Look::Asks),
        TaskState::Working | TaskState::Checking if run.state == RunState::Paused => {
            badge("Paused", Look::Quiet)
        }
        TaskState::Working => badge("Working", Look::Working),
        TaskState::Checking => badge("Checking", Look::Working),
        TaskState::Limited { until: Some(until) } => {
            badge(format!("Until {}", clock(*until)), Look::Asks)
        }
        TaskState::Limited { until: None } => badge("At its limit", Look::Asks),
        TaskState::Failed if task.attempts > 2 => badge("Failed 3 times", Look::Failed),
        TaskState::Failed if task.attempts == 2 => badge("Failed twice", Look::Failed),
        TaskState::Failed => badge("Failed", Look::Failed),
        TaskState::Stopped => badge("Stopped", Look::Failed),
        TaskState::Done => badge("Done", Look::Done),
    }
}

/// Where in the order a task runs, as the plan says it: "first", "after 1", "with 2", "last".
pub fn order(run: &Run, index: usize) -> String {
    let Some(task) = run.tasks.get(index) else {
        return String::new();
    };
    if run.tasks.len() == 1 {
        return String::new();
    }
    if is_last(run, task) {
        return "last".to_owned();
    }
    let place = |id: &str| run.tasks.iter().position(|t| t.id == id);
    let beside = run.tasks[..index]
        .iter()
        .position(|other| !task.needs.is_empty() && other.needs == task.needs);
    if let Some(other) = beside {
        return format!("with {}", other + 1);
    }
    match task.needs.iter().filter_map(|id| place(id)).max() {
        Some(after) => format!("after {}", after + 1),
        None if index == 0 => "first".to_owned(),
        None => "with 1".to_owned(),
    }
}

/// The line under a task in the Work list.
pub fn task_note(run: &Run, index: usize, now: i64) -> String {
    let Some(task) = run.tasks.get(index) else {
        return String::new();
    };
    match &task.state {
        TaskState::Waiting if run.state == RunState::NeedsApproval => match order(run, index) {
            order if order.is_empty() => "Starts when you agree".to_owned(),
            order => format!("Runs {order}"),
        },
        TaskState::Waiting if run.state == RunState::Scheduled => "Starts tonight".to_owned(),
        TaskState::Waiting => waits_for(run, task),
        TaskState::NeedsAnswer { .. } => "Waits for your answer".to_owned(),
        TaskState::Checking
            if !task.checks.is_empty() && task.checks.iter().all(|check| check.passed) =>
        {
            "Checks passed, now in review".to_owned()
        }
        TaskState::Working | TaskState::Checking => {
            let files = match task.may_change.first() {
                Some(first) if task.may_change.len() == 1 => format!("Changes {}", leaf(first)),
                Some(_) => format!("Changes {} files", task.may_change.len()),
                None => "Reads only".to_owned(),
            };
            match task.started {
                Some(started) => format!("{files}, {}", span(now - started)),
                None => files,
            }
        }
        TaskState::Limited { .. } => "Its agent reached a usage limit".to_owned(),
        TaskState::Failed => "Its checks failed".to_owned(),
        TaskState::Stopped => "You stopped it".to_owned(),
        TaskState::Done => task.summary.clone().unwrap_or_else(|| "Done".to_owned()),
    }
}

fn waits_for(run: &Run, task: &Task) -> String {
    if is_last(run, task) {
        return "Runs when the others are done".to_owned();
    }
    let open = task
        .needs
        .iter()
        .filter_map(|id| run.task(id))
        .find(|needed| needed.state != TaskState::Done);
    match open {
        Some(needed) => format!("Can start when {} is done", cut(&needed.title, 32)),
        None => "Waits for a free place".to_owned(),
    }
}

/// The last part of a path.
pub fn leaf(path: &str) -> &str {
    path.trim_end_matches(['/', '\\'])
        .rsplit(['/', '\\'])
        .next()
        .unwrap_or(path)
}

/// A length of time: "4 min", "1h 42m".
pub fn span(millis: i64) -> String {
    let minutes = millis.max(0) / 60_000;
    match (minutes / 60, minutes % 60) {
        (0, 0) => "under a minute".to_owned(),
        (0, m) => format!("{m} min"),
        (h, m) => format!("{h}h {m:02}m"),
    }
}

/// The local time of day of a moment in milliseconds: "03:40".
pub fn clock(millis: i64) -> String {
    chrono::DateTime::from_timestamp_millis(millis).map_or_else(String::new, |at| {
        at.with_timezone(&chrono::Local).format("%H:%M").to_string()
    })
}

/// The agent's name when no list of models knows its model.
pub fn agent_word(agent: &Agent) -> &'static str {
    match agent.kind.as_str() {
        "codex" => "Codex",
        "agy" => "Antigravity",
        "local" => "Local model",
        _ => "Claude",
    }
}

/// The question a notification asks, or none when the run waits for nobody.
pub fn ask_line(run: &Run) -> Option<(String, String)> {
    let question = run.asks_person().filter(|_| run.is_open())?;
    Some((
        question.id.clone(),
        format!("The Orchestrator asks: {}", cut(&question.text, 200)),
    ))
}

/// A line of code cut at its end, keeping its spaces.
pub fn cut_end(line: &str, max: usize) -> String {
    let mut shown: String = line.chars().take(max).collect();
    if shown.len() < line.len() {
        shown.push('…');
    }
    shown
}
