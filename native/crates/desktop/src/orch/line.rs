//! A run as a line of steps: which column each task stands in, what its card says, and the round that went back.
//! Pure words and places; the page draws them.

use super::words::{clock, cut, span, NAME_SHOWN};
use dawsha_orchestrator::factory::{Finding, Found, Role, Trying, ROUNDS_MAX};
use dawsha_orchestrator::{Run, RunState, Task, TaskState};

/// One column of the line, in its order.
#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord)]
pub enum Station {
    Plan,
    Build,
    Checks,
    TryIt,
    BreakIt,
    You,
}

/// How a card's second line is inked.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Mood {
    Quiet,
    Asks,
    Failed,
}

/// What a task's card says under its name.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Card {
    pub note: String,
    /// "4 min", "now", or nothing.
    pub time: String,
    pub mood: Mood,
    /// Failed or stopped: it can be done again.
    pub again: bool,
}

/// Where "Show" of the bottom line goes.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Target {
    Task(String),
    Findings,
}

/// The latest round that went back.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Back {
    /// The task's name, drawn strong.
    pub name: String,
    pub words: String,
    pub target: Target,
}

fn uses_try(run: &Run) -> bool {
    run.steps.try_it
        || run
            .tasks
            .iter()
            .any(|task| task.trying != Trying::No || !task.shots.is_empty())
}

pub fn uses_break(run: &Run) -> bool {
    run.steps.break_it
        || run.round > 0
        || !run.findings.is_empty()
        || run.tasks.iter().any(|task| task.role == Role::Break)
}

/// The columns this run has. Steps it does not use are left out.
pub fn stations(run: &Run) -> Vec<Station> {
    let mut all = vec![Station::Plan, Station::Build, Station::Checks];
    if uses_try(run) {
        all.push(Station::TryIt);
    }
    if uses_break(run) {
        all.push(Station::BreakIt);
    }
    all.push(Station::You);
    all
}

/// The column a task stands in; none for a clean-up, which the morning lists.
pub fn station_of(run: &Run, task: &Task) -> Option<Station> {
    match task.role {
        Role::Weed => return None,
        Role::Break => return Some(Station::BreakIt),
        Role::Build | Role::Fix => {}
    }
    let trying = task.trying == Trying::Now && uses_try(run);
    Some(match task.state {
        TaskState::Waiting
        | TaskState::Working
        | TaskState::Limited { .. }
        | TaskState::NeedsAnswer { .. }
        | TaskState::Stopped => Station::Build,
        TaskState::Checking | TaskState::Failed if trying => Station::TryIt,
        TaskState::Checking | TaskState::Failed => Station::Checks,
        TaskState::Done if run.is_open() && uses_break(run) => Station::BreakIt,
        TaskState::Done => Station::You,
    })
}

/// The tasks of one column, in the plan's order.
pub fn tasks_at(run: &Run, station: Station) -> Vec<&Task> {
    run.tasks
        .iter()
        .filter(|task| station_of(run, task) == Some(station))
        .collect()
}

/// The tasks of the agreed plan: what "6 tasks" counts.
pub fn planned(run: &Run) -> usize {
    run.tasks
        .iter()
        .filter(|task| task.role == Role::Build)
        .count()
}

/// Whether anything has reached this column yet.
pub fn reached(run: &Run, station: Station) -> bool {
    let started = !matches!(
        run.state,
        RunState::Planning | RunState::NeedsApproval | RunState::Scheduled
    );
    let any = |test: fn(&Task) -> bool| run.tasks.iter().any(test);
    match station {
        Station::Plan => started,
        Station::Build => started && any(|task| task.state != TaskState::Waiting),
        Station::Checks => any(|task| {
            matches!(
                task.state,
                TaskState::Checking | TaskState::Done | TaskState::Failed
            ) || !task.checks.is_empty()
        }),
        Station::TryIt => any(|task| task.trying != Trying::No || !task.shots.is_empty()),
        Station::BreakIt => run.round > 0 || any(|task| task.role == Role::Break),
        Station::You => true,
    }
}

fn plural(count: usize, one: &str, many: &str) -> String {
    if count == 1 {
        format!("1 {one}")
    } else {
        format!("{count} {many}")
    }
}

/// The quiet line under a column's name.
pub fn about(run: &Run, station: Station) -> String {
    match station {
        Station::Plan => match run.state {
            RunState::Planning => "Being written".to_owned(),
            RunState::NeedsApproval => "Waits for your yes".to_owned(),
            RunState::Scheduled => "Starts tonight".to_owned(),
            _ => "Agreed by you".to_owned(),
        },
        Station::Build => "Own worktree each".to_owned(),
        Station::Checks if run.checks.is_empty() => "None chosen".to_owned(),
        Station::Checks => cut(&run.checks.join(" and "), 28),
        Station::TryIt => "Leaves a picture".to_owned(),
        Station::BreakIt => {
            let now = run
                .tasks
                .iter()
                .filter(|task| task.role == Role::Break && !ended(task))
                .count();
            match (now, run.round) {
                (0, 0) => "Agents that did not write it".to_owned(),
                (0, round) => format!("{} done", plural(round as usize, "round", "rounds")),
                (now, _) => plural(now, "new agent", "new agents"),
            }
        }
        Station::You => "Review and merge".to_owned(),
    }
}

fn ended(task: &Task) -> bool {
    matches!(
        task.state,
        TaskState::Done | TaskState::Failed | TaskState::Stopped
    )
}

/// The Plan column's own card: how many tasks, and whether any share a file.
pub fn plan_card(run: &Run) -> (String, String) {
    let count = planned(run);
    if run.state == RunState::Planning || count == 0 {
        return (
            "Writing the plan".to_owned(),
            "Nothing starts before you agree".to_owned(),
        );
    }
    let build: Vec<&Task> = run
        .tasks
        .iter()
        .filter(|task| task.role == Role::Build)
        .collect();
    let shared = build
        .iter()
        .filter(|task| {
            build.iter().any(|other| {
                other.id != task.id && other.may_change.iter().any(|p| task.may_change.contains(p))
            })
        })
        .count();
    let note = match shared {
        0 => "None change the same file".to_owned(),
        shared => format!("{shared} change the same file, in turn"),
    };
    (plural(count, "task", "tasks"), note)
}

fn steps_note(task: &Task) -> String {
    let all = task.steps.len();
    if all == 0 {
        return "Working".to_owned();
    }
    let at = (task.steps.iter().filter(|step| step.done).count() + 1).min(all);
    format!("Step {at} of {all}")
}

fn since(at: Option<i64>, now: i64) -> String {
    match at {
        Some(at) if now - at >= 60_000 => span(now - at),
        Some(_) => "now".to_owned(),
        None => String::new(),
    }
}

fn found_by(run: &Run, task: &Task) -> usize {
    shown(run)
        .filter(|finding| finding.by.as_deref() == Some(task.id.as_str()))
        .count()
}

/// What the card of `task` says.
pub fn card(run: &Run, task: &Task, now: i64) -> Card {
    let quiet = |note: &str, time: String| Card {
        note: note.to_owned(),
        time,
        mood: Mood::Quiet,
        again: false,
    };
    let paused = run.state == RunState::Paused;
    if task.role == Role::Break {
        let found = match found_by(run, task) {
            0 => String::new(),
            count => format!("{count} found"),
        };
        return match task.state {
            TaskState::Waiting => quiet("Next", String::new()),
            TaskState::Done => quiet("Tried to break it", found),
            TaskState::Failed | TaskState::Stopped => quiet("Ended early", found),
            _ if paused => quiet("Paused", found),
            _ => quiet("Trying to break it", found),
        };
    }
    match &task.state {
        TaskState::Waiting => quiet("Next", String::new()),
        TaskState::Working if paused => quiet("Paused", String::new()),
        TaskState::Working => Card {
            note: steps_note(task),
            ..quiet("", since(task.started, now))
        },
        TaskState::NeedsAnswer { .. } => Card {
            mood: Mood::Asks,
            ..quiet("Waits for your answer", String::new())
        },
        TaskState::Limited { until } => Card {
            mood: Mood::Asks,
            ..quiet(
                "At its usage limit",
                until.map_or_else(String::new, |until| format!("until {}", clock(until))),
            )
        },
        TaskState::Checking if paused => quiet("Paused", String::new()),
        TaskState::Checking if task.trying == Trying::Now => {
            quiet("Opening the app", "now".to_owned())
        }
        TaskState::Checking => quiet("Checks running", "now".to_owned()),
        TaskState::Failed => Card {
            mood: Mood::Failed,
            again: true,
            ..quiet(&failed_note(task), String::new())
        },
        TaskState::Stopped => Card {
            mood: Mood::Failed,
            again: true,
            ..quiet("You stopped it", String::new())
        },
        TaskState::Done if run.is_open() => quiet("Waits for the rest", String::new()),
        TaskState::Done => quiet("Done", String::new()),
    }
}

fn failed_note(task: &Task) -> String {
    match task.checks.iter().find(|check| !check.passed) {
        Some(check) => format!("{} failed", cut(&check.name, 20)),
        None if task.trying == Trying::Now => "Did not work in the app".to_owned(),
        None => "Its checks failed".to_owned(),
    }
}

fn times(count: u32) -> String {
    match count {
        1 => "once".to_owned(),
        2 => "twice".to_owned(),
        count => format!("{count} times"),
    }
}

fn finding_back(run: &Run, finding: &Finding) -> Option<Back> {
    let about = finding.about.as_deref().and_then(|id| run.task(id))?;
    let end = match finding.state {
        Found::Fixed => "Fixed.",
        Found::Fixing if fix_waits(run, finding) => "Its fix is next.",
        Found::Fixing => "Being fixed.",
        Found::Left => "Still open.",
        Found::Open | Found::NotShown => "Waits for its fix.",
    };
    Some(Back {
        name: cut(&about.title, NAME_SHOWN),
        words: format!("went back: {}. {end}", cut(&finding.title, 90)),
        target: Target::Findings,
    })
}

/// The latest thing that went back a step: a finding sent to its task, else the task that was tried again last.
pub fn went_back(run: &Run) -> Option<Back> {
    let finding = run
        .findings
        .iter()
        .filter(|finding| finding.state != Found::NotShown)
        .max_by_key(|finding| finding.at)
        .and_then(|finding| finding_back(run, finding));
    if finding.is_some() {
        return finding;
    }
    let task = run
        .tasks
        .iter()
        .filter(|task| {
            task.attempts >= 2 || (task.attempts == 1 && task.state == TaskState::Failed)
        })
        .max_by_key(|task| task.ended.or(task.started).unwrap_or(0))?;
    let back = if task.state == TaskState::Failed {
        task.attempts
    } else {
        task.attempts - 1
    };
    let end = match task.state {
        TaskState::Done => match back {
            1 => "Fixed on the second try.".to_owned(),
            _ => "Fixed in the end.".to_owned(),
        },
        TaskState::Failed => format!("{}.", failed_note(task)),
        _ => "It is working on it again.".to_owned(),
    };
    Some(Back {
        name: cut(&task.title, NAME_SHOWN),
        words: format!("went back {}. {end}", times(back)),
        target: Target::Task(task.id.clone()),
    })
}

/// The findings that were really shown.
pub fn shown(run: &Run) -> impl Iterator<Item = &Finding> {
    run.findings
        .iter()
        .filter(|finding| finding.state != Found::NotShown)
}

/// Whether agents are trying to break it right now.
pub fn breaking(run: &Run) -> bool {
    run.tasks
        .iter()
        .any(|task| task.role == Role::Break && !ended(task))
}

/// "2 found, 1 fixed".
pub fn found_line(run: &Run) -> String {
    let found = shown(run).count();
    let fixed = shown(run).filter(|f| f.state == Found::Fixed).count();
    match (found, fixed) {
        (0, _) if run.round == 0 || breaking(run) => "Nothing yet".to_owned(),
        (0, _) => "Nothing found".to_owned(),
        (found, 0) => format!("{found} found"),
        (found, fixed) => format!("{found} found, {fixed} fixed"),
    }
}

/// The line under "Trying to break it".
pub fn break_sub(run: &Run) -> String {
    let agents = run
        .tasks
        .iter()
        .filter(|task| task.role == Role::Break)
        .filter(|task| !ended(task))
        .count();
    let round = run.round.clamp(1, ROUNDS_MAX);
    match agents {
        0 if run.round == 0 => "Starts when every task is in".to_owned(),
        0 => format!(
            "Agents that did not write this code, {} of {ROUNDS_MAX} done",
            plural(run.round.min(ROUNDS_MAX) as usize, "round", "rounds")
        ),
        1 => format!("One agent that did not write this code, round {round} of {ROUNDS_MAX}"),
        count => {
            format!("{count} agents that did not write this code, round {round} of {ROUNDS_MAX}")
        }
    }
}

/// Whether the fix is planned but nobody works on it yet.
pub fn fix_waits(run: &Run, finding: &Finding) -> bool {
    let fix = finding.fix.as_deref().and_then(|id| run.task(id));
    finding.state == Found::Fixing && fix.is_some_and(|task| task.state == TaskState::Waiting)
}

/// What became of a finding, in a sentence.
pub fn finding_note(run: &Run, finding: &Finding) -> String {
    let name = |id: &Option<String>| {
        id.as_deref()
            .and_then(|id| run.task(id))
            .map(|task| cut(&task.title, 40))
    };
    match finding.state {
        Found::Open => "Shown. Its fix has not started yet.".to_owned(),
        Found::Fixing if fix_waits(run, finding) => "Its fix waits for its turn.".to_owned(),
        Found::Fixing => "An agent is fixing it.".to_owned(),
        Found::Fixed => {
            let sent = name(&finding.about)
                .map_or_else(String::new, |about| format!("Sent back to {about}. "));
            let check = if finding.check.is_some() {
                " A test guards it now."
            } else {
                ""
            };
            format!("{sent}Fixed.{check}")
        }
        Found::NotShown => {
            "The agent could not show it happening. Listed here, not sent back.".to_owned()
        }
        Found::Left => "Still open. You see it with the pull request.".to_owned(),
    }
}

/// The night's problems in a sentence, for the morning's heading; none when nothing was shown.
pub fn problems_line(run: &Run) -> Option<String> {
    let found = shown(run).count();
    let fixed = shown(run).filter(|f| f.state == Found::Fixed).count();
    let were = match found {
        0 => return None,
        1 => "One problem was",
        2 => "Two problems were",
        _ => "",
    };
    let start = if were.is_empty() {
        format!("{found} problems were")
    } else {
        were.to_owned()
    };
    let end = match (found, fixed) {
        (1, 1) => "it is fixed".to_owned(),
        (1, _) => "it is still open".to_owned(),
        (2, 2) => "both are fixed".to_owned(),
        (found, fixed) if found == fixed => "all are fixed".to_owned(),
        (_, 0) => "none is fixed yet".to_owned(),
        (_, fixed) => format!("{fixed} are fixed"),
    };
    Some(format!("{start} found by trying to break it, and {end}."))
}

/// What a clean-up changed: "receipt.ts, 48 lines less".
pub fn weed_note(weed: &dawsha_orchestrator::factory::Weed) -> String {
    let files = match weed.files.as_slice() {
        [] => String::new(),
        [one] => cut(super::words::leaf(one), 40),
        many => format!("{} files", many.len()),
    };
    let lines = match (weed.removed, weed.added) {
        (removed, added) if removed > added => {
            plural((removed - added) as usize, "line less", "lines less")
        }
        (removed, added) if added > removed => {
            plural((added - removed) as usize, "line more", "lines more")
        }
        (0, 0) => String::new(),
        _ => "same length".to_owned(),
    };
    match (files.is_empty(), lines.is_empty()) {
        (true, _) => lines,
        (_, true) => files,
        _ => format!("{files}, {lines}"),
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::orch::example;

    fn run(kind: &str) -> Run {
        example::run(kind, "C:\\demo", 1_800_000_000_000).expect("an example")
    }

    fn at(run: &Run, id: &str) -> Option<Station> {
        station_of(run, run.task(id).expect("the task"))
    }

    #[test]
    fn every_task_state_stands_in_its_column() {
        let mut run = run("line");
        assert_eq!(
            stations(&run),
            [
                Station::Plan,
                Station::Build,
                Station::Checks,
                Station::TryIt,
                Station::BreakIt,
                Station::You
            ]
        );
        let mut place = |state: TaskState, trying: Trying| {
            run.tasks[0].state = state;
            run.tasks[0].trying = trying;
            station_of(&run, &run.tasks[0])
        };
        let build = Some(Station::Build);
        assert_eq!(place(TaskState::Waiting, Trying::No), build);
        assert_eq!(place(TaskState::Working, Trying::No), build);
        assert_eq!(place(TaskState::Limited { until: None }, Trying::No), build);
        let asks = TaskState::NeedsAnswer {
            question: "q".into(),
        };
        assert_eq!(place(asks, Trying::No), build);
        assert_eq!(place(TaskState::Stopped, Trying::No), build);
        assert_eq!(
            place(TaskState::Checking, Trying::No),
            Some(Station::Checks)
        );
        assert_eq!(
            place(TaskState::Checking, Trying::Done),
            Some(Station::Checks)
        );
        assert_eq!(
            place(TaskState::Checking, Trying::Now),
            Some(Station::TryIt)
        );
        assert_eq!(place(TaskState::Failed, Trying::No), Some(Station::Checks));
        assert_eq!(place(TaskState::Failed, Trying::Now), Some(Station::TryIt));
        assert_eq!(place(TaskState::Done, Trying::Done), Some(Station::BreakIt));
    }

    #[test]
    fn a_run_without_the_new_steps_has_four_columns_and_done_tasks_wait_for_you() {
        let run = run("main");
        assert_eq!(
            stations(&run),
            [Station::Plan, Station::Build, Station::Checks, Station::You]
        );
        assert_eq!(at(&run, "stamps"), Some(Station::You));
        assert_eq!(at(&run, "shop"), Some(Station::Build));
        assert!(card(&run, run.task("shop").expect("shop"), 0).mood == Mood::Asks);
    }

    #[test]
    fn breakers_stand_in_break_it_and_a_weed_stands_nowhere() {
        let broke = run("broke");
        assert_eq!(at(&broke, "break-1-a"), Some(Station::BreakIt));
        assert_eq!(found_line(&broke), "2 found, 1 fixed");
        assert_eq!(
            crate::orch::words::step_lines(
                "1. Open the page. 2. Press Pay. Expected: 1 stamp. Came: 2. 3. Reload."
            ),
            "1. Open the page.\n2. Press Pay.\nExpected: 1 stamp.\nCame: 2.\n3. Reload."
        );
        let back = went_back(&broke).expect("something went back");
        assert_eq!(back.target, Target::Findings);
        let mut weeds = run("weeds");
        assert!(weeds
            .tasks
            .iter()
            .all(|t| at(&weeds, &t.id) == Some(Station::You)));
        weeds.tasks[0].role = Role::Weed;
        assert_eq!(station_of(&weeds, &weeds.tasks[0]), None);
        assert_eq!(weed_note(&weeds.weeds[0]), "receipt.ts, 48 lines less");
        assert_eq!(
            problems_line(&weeds).as_deref(),
            Some("Two problems were found by trying to break it, and both are fixed.")
        );
    }

    #[test]
    fn a_failed_or_stopped_task_can_be_tried_again_and_says_why() {
        let mut run = run("failed");
        let failed = card(&run, run.task("tests").expect("tests"), 0);
        assert!(failed.again && failed.mood == Mood::Failed);
        assert_eq!(failed.note, "Tests failed");
        run.tasks[1].state = TaskState::Stopped;
        assert!(card(&run, &run.tasks[1], 0).again);
        let back = went_back(&run).expect("the failed task went back");
        assert_eq!(back.target, Target::Task("tests".into()));
    }
}
