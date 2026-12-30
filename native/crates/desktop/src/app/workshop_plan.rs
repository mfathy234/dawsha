//! The planning rooms of the Workshop: which Orchestrator runs get one, and what the cards on their boards say. It
//! only reads the runs; what the person presses beside the picture goes the way the Orchestrator's own page sends it.

use super::App;
use crate::orch::words;
use crate::pane::Kind;
use crate::workshop::facts::key_of;
use crate::workshop::planning::{Board, Card, Column, BOARDS, CARDS};
use dawsha_orchestrator::{Agent, Run, RunState, Task, TaskState};
use std::sync::Arc;

/// The most letters of a task's name on its card.
const TITLE: usize = 40;
/// Set in the key of a run, so that it is never the number of a session.
const RUN: u64 = 1 << 63;

fn kind(agent: &Agent) -> Kind {
    match agent.kind.as_str() {
        "codex" | "local" => Kind::Codex,
        "agy" => Kind::Antigravity,
        _ => Kind::Claude,
    }
}

/// Whether the task began: its work has a branch.
fn began(task: &Task) -> bool {
    task.branch.is_some()
}

fn column(task: &Task) -> Column {
    match task.state {
        TaskState::Waiting | TaskState::Stopped => Column::Waiting,
        TaskState::NeedsAnswer { .. } if !began(task) => Column::Waiting,
        TaskState::NeedsAnswer { .. } | TaskState::Working | TaskState::Limited { .. } => {
            Column::Working
        }
        TaskState::Checking | TaskState::Failed => Column::Checking,
        TaskState::Done => Column::Done,
    }
}

/// The line under the name of a task.
fn note(run: &Run, task: &Task) -> String {
    let agent = words::agent_word(&task.agent);
    match &task.state {
        TaskState::NeedsAnswer { .. } => "Asks you something".to_owned(),
        TaskState::Done => format!("{agent}, checks passed"),
        TaskState::Checking => format!("{agent}, checks are running"),
        TaskState::Failed => format!("{agent}, checks failed"),
        TaskState::Limited { .. } => format!("{agent}, waits for its limit"),
        TaskState::Working => agent.to_owned(),
        TaskState::Stopped => "Stopped".to_owned(),
        TaskState::Waiting => {
            let needs = task.needs.first().and_then(|id| run.task(id));
            match needs.filter(|needed| needed.state != TaskState::Done) {
                Some(needed) => format!("after {}", words::cut(&needed.title, TITLE)),
                None => "Ready to start".to_owned(),
            }
        }
    }
}

fn card(run: &Run, task: &Task) -> Card {
    let asks = matches!(task.state, TaskState::NeedsAnswer { .. });
    let works = matches!(
        task.state,
        TaskState::Working | TaskState::Checking | TaskState::Limited { .. }
    );
    Card {
        key: key_of(&task.id),
        title: words::cut(&task.title, TITLE),
        note: note(run, task),
        column: column(task),
        kind: kind(&task.agent),
        asks,
        held: works || (asks && began(task)),
    }
}

/// The key of a run among the people of the Workshop.
pub fn key(run: &Run) -> u64 {
    key_of(&run.id) | RUN
}

fn board(run: &Run) -> Board {
    let plans = matches!(run.state, RunState::Planning | RunState::NeedsApproval);
    Board {
        key: key(run),
        run: run.id.clone(),
        name: crate::recent::label(&run.project),
        lead: kind(&run.planner),
        talks: plans || run.asks_person().is_some(),
        cards: run
            .tasks
            .iter()
            .take(CARDS)
            .map(|task| card(run, task))
            .collect(),
    }
}

/// The runs that have a planning room, and how many more would have one if there were room. An open run has one; a
/// finished one keeps it while its own session is open, so that the person can look at the result there.
pub fn boards(app: &App) -> (Vec<Board>, usize) {
    let runs = app.orch_runs();
    let finished =
        |run: &Run| run.state == RunState::Done && app.orch_session(&run.id, None).is_some();
    let open = runs.iter().filter(|run| run.is_open());
    let done = runs.iter().filter(|run| finished(run));
    let wanted: Vec<&Run> = open.chain(done).map(Arc::as_ref).collect();
    let mut shown: Vec<&Run> = wanted.iter().take(BOARDS).copied().collect();
    // In the order the runs were started, so no room changes its place when another run ends.
    let place = |run: &Run| runs.iter().position(|one| one.id == run.id);
    shown.sort_by_key(|run| place(run));
    let more = wanted.len() - shown.len();
    (shown.into_iter().map(board).collect(), more)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_card_hangs_where_its_task_is_and_only_a_started_task_has_somebody() {
        let asks = || TaskState::NeedsAnswer {
            question: "q".into(),
        };
        let mut run =
            crate::orch::example::run("main", "C:\\demo", 1_800_000_000_000).expect("an example");
        let states = [
            (TaskState::Done, true),
            (TaskState::Checking, true),
            (TaskState::Working, true),
            (asks(), true),
            (asks(), false),
            (TaskState::Waiting, false),
        ];
        run.tasks.truncate(states.len());
        assert_eq!(run.tasks.len(), states.len());
        for (task, (state, began)) in run.tasks.iter_mut().zip(states) {
            task.state = state;
            task.branch = began.then(|| format!("run/{}", task.id));
            task.needs.clear();
        }
        run.questions.clear();
        run.tasks[5].needs = vec![run.tasks[2].id.clone()];
        let after = format!("after {}", words::cut(&run.tasks[2].title, TITLE));
        let board = board(&run);
        let columns: Vec<Column> = board.cards.iter().map(|card| card.column).collect();
        assert_eq!(
            columns,
            [
                Column::Done,
                Column::Checking,
                Column::Working,
                Column::Working,
                Column::Waiting,
                Column::Waiting
            ]
        );
        let held: Vec<bool> = board.cards.iter().map(|card| card.held).collect();
        assert_eq!(held, [false, true, true, true, false, false]);
        assert!(board.cards[3].asks && board.cards[4].asks && !board.cards[2].asks);
        assert_eq!(board.cards[5].note, after);
        assert!(board.key & RUN != 0 && !board.talks);
    }
}
