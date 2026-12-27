//! What happens after the tasks of the plan are built: each is tried in the app, other agents try to break the whole,
//! what they show is mended inside the files the plan already allows, and at night small clean-ups wait for the person.
//! Pure rules; the window starts the sessions and reads the pictures.

use crate::factory::{
    is_picture, Finding, Found, Kept, Role, Shot, Trying, Weed, BREAKERS, ROUNDS_MAX, SHOTS_MAX,
    WEEDS_MAX,
};
use crate::flow::{cut, map_task};
use crate::model::{Agent, Run, RunState, Size, Task, TaskState};

/// The most findings one run keeps.
pub const FINDINGS_MAX: usize = 40;
/// The most files listed with one clean-up.
pub const WEED_FILES: usize = 100;
const TITLE: usize = 80;
const WHAT: usize = 600;
const STEPS: usize = 1_200;
const NOTE: usize = 300;
const CHECK: usize = 120;
/// Who each agent that tries to break the work pretends to be.
pub const USERS: [&str; BREAKERS] = ["a user in a hurry", "a user who gives wrong or odd input"];

/// The tools of the `dawsha-orchestrator` server a task's session may use.
pub fn tools_of(role: Role) -> &'static [&'static str] {
    match role {
        Role::Build | Role::Fix => &["ask", "report", "work_get", "rules_get", "tried"],
        Role::Break => &["report", "work_get", "rules_get", "found"],
        Role::Weed => &["report", "work_get", "rules_get", "weed"],
    }
}

/// Whether a task can still do something by itself. A failed or stopped one waits for the person's Try again.
pub fn live(task: &Task) -> bool {
    !matches!(
        task.state,
        TaskState::Done | TaskState::Failed | TaskState::Stopped
    )
}

fn free(tasks: &[Task], wanted: String) -> String {
    let mut id = wanted;
    while tasks.iter().any(|task| task.id == id) {
        id.push('x');
    }
    id
}

fn added(id: String, title: String, goal: String, role: Role, agent: Agent) -> Task {
    Task {
        id,
        title,
        goal,
        may_change: Vec::new(),
        reads: Vec::new(),
        needs: Vec::new(),
        size: Size::Normal,
        agent,
        state: TaskState::Waiting,
        steps: Vec::new(),
        branch: None,
        worktree: None,
        session: None,
        attempts: 0,
        checks: Vec::new(),
        summary: None,
        changed: Vec::new(),
        started: None,
        ended: None,
        role,
        trying: Trying::No,
        shots: Vec::new(),
    }
}

/// The agents that try to break the work: the hard one and the planner, whoever wrote less of it first. An agent
/// without Dawsha's tools could not report what it found.
fn breakers(run: &Run) -> Vec<Agent> {
    let wrote = |agent: &Agent| -> usize {
        run.tasks
            .iter()
            .filter(|task| task.role == Role::Build && task.agent.kind == agent.kind)
            .map(|task| task.changed.len().max(1))
            .sum()
    };
    let mut able: Vec<&Agent> = [&run.hard, &run.planner]
        .into_iter()
        .filter(|agent| agent.kind != "agy")
        .collect();
    able.sort_by_key(|agent| wrote(agent));
    if able.is_empty() {
        able.push(&run.planner);
    }
    (0..BREAKERS)
        .map(|at| able[at % able.len()].clone())
        .collect()
}

/// One more round of agents that try to break it, when the last one showed something or none ran yet.
fn round(run: &Run) -> Option<Run> {
    let shown = run.round == 0
        || run
            .findings
            .iter()
            .any(|f| f.round == run.round && f.state != Found::NotShown);
    if !shown || run.round >= ROUNDS_MAX {
        return None;
    }
    let number = run.round + 1;
    let mut tasks = run.tasks.clone();
    for (agent, (user, letter)) in breakers(run).into_iter().zip(USERS.iter().zip('a'..)) {
        let id = free(&tasks, format!("break-{number}-{letter}"));
        let title = cut(&format!("Break it as {user}"), TITLE);
        let goal = format!("Shows what goes wrong for {user}, round {number}.");
        tasks.push(added(id, title, goal, Role::Break, agent));
    }
    Some(Run {
        tasks,
        round: number,
        ..run.clone()
    })
}

/// Every file the tasks of the plan may change, once.
fn agreed(run: &Run) -> Vec<String> {
    let mut all: Vec<String> = Vec::new();
    for path in run
        .tasks
        .iter()
        .filter(|task| task.role == Role::Build)
        .flat_map(|task| &task.may_change)
    {
        if !all.contains(path) {
            all.push(path.clone());
        }
    }
    all
}

/// A task for every shown finding that has none. It may change what the task it is about may change, else what the
/// whole agreed plan may change: never more.
fn fixes(run: &Run) -> Option<Run> {
    let mut tasks = run.tasks.clone();
    let mut any = false;
    let findings = run
        .findings
        .iter()
        .map(|finding| {
            if finding.state != Found::Open || finding.fix.is_some() {
                return finding.clone();
            }
            any = true;
            let about = finding
                .about
                .as_deref()
                .and_then(|id| run.task(id))
                .filter(|task| task.role == Role::Build);
            let agent = about.map_or_else(|| run.planner.clone(), |task| task.agent.clone());
            let id = free(&tasks, format!("fix-{}", finding.id));
            let title = cut(&format!("Fix: {}", finding.title), TITLE);
            // Its goal is Dawsha's own sentence; what the finder wrote reaches the fixer marked as a report.
            let goal = "The problem no longer happens, and a test guards it.".to_string();
            let mut task = added(id.clone(), title, goal, Role::Fix, agent);
            task.may_change = about.map_or_else(|| agreed(run), |task| task.may_change.clone());
            tasks.push(task);
            Finding {
                state: Found::Fixing,
                fix: Some(id),
                ..finding.clone()
            }
        })
        .collect();
    any.then(|| Run {
        tasks,
        findings,
        ..run.clone()
    })
}

/// Every finding in the state its fix is in.
fn reconciled(run: &Run) -> Run {
    let findings = run
        .findings
        .iter()
        .map(|finding| {
            let Some(task) = finding.fix.as_deref().and_then(|id| run.task(id)) else {
                return finding.clone();
            };
            let state = match task.state {
                TaskState::Done => Found::Fixed,
                _ if live(task) => Found::Fixing,
                _ => Found::Left,
            };
            Finding {
                state,
                ..finding.clone()
            }
        })
        .collect();
    Run {
        findings,
        ..run.clone()
    }
}

/// What is still open when the rounds are over stays for the person.
fn left(run: &Run) -> Run {
    let findings = run
        .findings
        .iter()
        .map(|finding| match finding.state {
            Found::Open | Found::Fixing => Finding {
                state: Found::Left,
                ..finding.clone()
            },
            _ => finding.clone(),
        })
        .collect();
    Run {
        findings,
        ..run.clone()
    }
}

/// The run as it goes on once its plan is built: more rounds of breaking and fixing, the night's clean-ups, then Done.
/// A task Dawsha added that failed or was stopped never holds the run. `night` says whether clean-ups may start now.
pub fn onward(run: &Run, night: bool, now: i64) -> Run {
    let open = matches!(
        run.state,
        RunState::Working | RunState::Paused | RunState::Scheduled
    );
    let plan = || run.tasks.iter().filter(|task| task.role == Role::Build);
    if !open || plan().count() == 0 || plan().any(|task| task.state != TaskState::Done) {
        return run.clone();
    }
    let run = reconciled(run);
    if run.tasks.iter().any(|t| t.role != Role::Build && live(t)) {
        return run;
    }
    if run.steps.break_it {
        if let Some(next) = fixes(&run).or_else(|| round(&run)) {
            return next;
        }
    }
    let run = left(&run);
    let weeded = run.tasks.iter().any(|task| task.role == Role::Weed);
    if run.steps.weed && night && !weeded {
        let mut tasks = run.tasks.clone();
        let id = free(&tasks, "weed-1".into());
        let goal = "Small clean-ups, each one waits for you.".to_string();
        let agent = run.planner.clone();
        tasks.push(added(id, "Weeding".into(), goal, Role::Weed, agent));
        return Run { tasks, ..run };
    }
    Run {
        state: RunState::Done,
        ended: Some(now),
        ..run
    }
}

/// The task's checks passed: its agent opens the app now.
pub fn try_now(run: &Run, id: &str) -> Run {
    try_ended(run, id, Trying::Now)
}

/// Where trying the task in the app stands from now on.
pub fn try_ended(run: &Run, id: &str, how: Trying) -> Run {
    map_task(run, id, |task| Task {
        trying: how,
        ..task.clone()
    })
}

/// What an agent says it tried. `picture` is the id of a picture Dawsha already keeps.
#[derive(Debug, Clone, Copy, Default)]
pub struct Tried<'a> {
    pub title: &'a str,
    pub worked: bool,
    pub note: &'a str,
    pub picture: Option<&'a str>,
}

/// Keeps one thing tried in the app; trying the same thing again takes the old one's place. Gives the picture that
/// is no longer shown, too.
pub fn tried(run: &Run, id: &str, said: &Tried, now: i64) -> Result<(Run, Vec<String>), String> {
    let task = run.task(id).ok_or("There is no such task.")?;
    if !matches!(task.role, Role::Build | Role::Fix) {
        return Err("Only a task that builds or fixes shows what it tried.".into());
    }
    let title = cut(said.title, TITLE);
    if title.is_empty() {
        return Err("Give a title: what you tried.".into());
    }
    let shot = Shot {
        title: title.clone(),
        worked: said.worked,
        note: cut(said.note, NOTE),
        picture: said
            .picture
            .filter(|id| is_picture(id))
            .unwrap_or_default()
            .to_string(),
        at: now,
    };
    let others = task.shots.iter().filter(|held| held.title != title);
    let over = (others.clone().count() + 1).saturating_sub(SHOTS_MAX);
    let shots: Vec<Shot> = others.skip(over).cloned().chain([shot]).collect();
    let gone = task
        .shots
        .iter()
        .map(|held| held.picture.clone())
        .filter(|old| !old.is_empty() && shots.iter().all(|kept| kept.picture != *old))
        .collect();
    let next = map_task(run, id, |task| Task {
        shots: shots.clone(),
        ..task.clone()
    });
    Ok((next, gone))
}

/// The next id after the ones held: `f3` after `f1` and `f2`.
fn numbered<'a>(letter: char, held: impl Iterator<Item = &'a str>) -> String {
    let last = held
        .filter_map(|id| id.strip_prefix(letter)?.parse::<u32>().ok())
        .max()
        .unwrap_or(0);
    format!("{letter}{}", last + 1)
}

/// What an agent says it found.
#[derive(Debug, Clone, Copy, Default)]
pub struct Said<'a> {
    pub title: &'a str,
    pub what: &'a str,
    pub steps: &'a str,
    /// It saw the problem really happen.
    pub shown: bool,
    pub picture: Option<&'a str>,
    /// The task of the plan whose work it is about.
    pub about: Option<&'a str>,
}

/// Adds a finding of the task `by`, which must be one that tries to break the work. Gives its id, or none when one
/// with the same title is listed already.
pub fn found(run: &Run, by: &str, said: &Said, now: i64) -> Result<(Run, Option<String>), String> {
    let task = run.task(by).ok_or("There is no such task.")?;
    if task.role != Role::Break || !live(task) {
        return Err("Only a task that tries to break the work reports findings.".into());
    }
    let title = cut(said.title, TITLE);
    let what = cut(said.what, WHAT);
    if title.is_empty() || what.is_empty() {
        return Err("Give a title, and say in what what goes wrong.".into());
    }
    let known = title.to_lowercase();
    if run.findings.iter().any(|f| f.title.to_lowercase() == known) {
        return Ok((run.clone(), None));
    }
    if run.findings.len() >= FINDINGS_MAX {
        return Err("The list of findings is full. Finish with `report`.".into());
    }
    let id = numbered('f', run.findings.iter().map(|f| f.id.as_str()));
    let finding = Finding {
        id: id.clone(),
        title,
        what,
        steps: said.steps.trim().chars().take(STEPS).collect(),
        picture: said.picture.filter(|p| is_picture(p)).map(str::to_string),
        state: if said.shown {
            Found::Open
        } else {
            Found::NotShown
        },
        round: run.round,
        by: Some(by.to_owned()),
        about: said
            .about
            .filter(|id| run.task(id).is_some_and(|t| t.role == Role::Build))
            .map(str::to_string),
        fix: None,
        check: None,
        at: now,
    };
    let findings = run.findings.iter().cloned().chain([finding]).collect();
    let next = Run {
        findings,
        ..run.clone()
    };
    Ok((next, Some(id)))
}

/// Whether a file looks like one that holds tests, from its name alone.
pub fn looks_like_test(file: &str) -> bool {
    let file = file.replace('\\', "/");
    let (folders, name) = file.rsplit_once('/').unwrap_or(("", &file));
    let in_folder = folders.split('/').any(|folder| {
        matches!(
            folder.to_lowercase().as_str(),
            "test" | "tests" | "spec" | "specs" | "__tests__" | "e2e"
        )
    });
    let stem = name.split('.').next().unwrap_or_default();
    let word = |word: &str| matches!(word, "test" | "tests" | "spec" | "specs");
    let worded = name.to_lowercase().split(['.', '_', '-']).any(word);
    let camel = ["Test", "Tests", "Spec"]
        .iter()
        .any(|end| stem.ends_with(end));
    in_folder || worded || camel
}

/// Keeps the line a fix says about the test it added, when its work really changed a file that holds tests. Call it
/// once the fix passed its checks.
pub fn check_said(run: &Run, fix: &str, line: &str) -> Run {
    let line = cut(line, CHECK);
    let tested = run
        .task(fix)
        .is_some_and(|task| task.changed.iter().any(|file| looks_like_test(file)));
    if line.is_empty() || !tested {
        return run.clone();
    }
    let findings = run
        .findings
        .iter()
        .map(|finding| {
            if finding.fix.as_deref() == Some(fix) {
                Finding {
                    check: Some(line.clone()),
                    ..finding.clone()
                }
            } else {
                finding.clone()
            }
        })
        .collect();
    Run {
        findings,
        ..run.clone()
    }
}

/// A commit's full name as git writes it.
pub fn is_commit(name: &str) -> bool {
    matches!(name.len(), 40 | 64) && name.bytes().all(|b| b.is_ascii_hexdigit())
}

/// Whether one more clean-up fits this night.
pub fn weed_room(run: &Run) -> bool {
    run.weeds.len() < WEEDS_MAX
}

/// One more clean-up, already committed on the weeding branch. It waits for the person.
pub fn weeded(
    run: &Run,
    title: &str,
    files: &[String],
    lines: (u32, u32),
    commit: &str,
) -> Result<Run, String> {
    if !weed_room(run) {
        return Err(format!("{WEEDS_MAX} clean-ups are enough for one night."));
    }
    if !is_commit(commit) {
        return Err("The clean-up could not be committed.".into());
    }
    let weed = Weed {
        id: numbered('w', run.weeds.iter().map(|w| w.id.as_str())),
        title: cut(title, TITLE),
        files: files.iter().take(WEED_FILES).cloned().collect(),
        added: lines.0,
        removed: lines.1,
        commit: commit.to_string(),
        state: Kept::Waiting,
    };
    Ok(Run {
        weeds: run.weeds.iter().cloned().chain([weed]).collect(),
        ..run.clone()
    })
}

/// What the person did with a clean-up. One that is in the run's branch stays there.
pub fn weed_set(run: &Run, id: &str, state: Kept) -> Result<Run, String> {
    let held = run
        .weeds
        .iter()
        .find(|weed| weed.id == id)
        .ok_or("That clean-up is no longer on the list.")?;
    if held.state == Kept::Kept {
        return Err("That clean-up is already in the run's branch.".into());
    }
    let weeds = run
        .weeds
        .iter()
        .map(|weed| {
            if weed.id == id {
                Weed {
                    state,
                    ..weed.clone()
                }
            } else {
                weed.clone()
            }
        })
        .collect();
    Ok(Run {
        weeds,
        ..run.clone()
    })
}

/// The name of a new picture: only such a name ever becomes a file.
pub fn picture_id() -> String {
    let id = uuid::Uuid::new_v4().simple().to_string();
    id.chars().take(crate::factory::PICTURE_ID).collect()
}
