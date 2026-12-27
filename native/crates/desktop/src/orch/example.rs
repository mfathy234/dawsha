//! A made-up run in every state, so the screens can be tested and photographed without starting anything.

use dawsha_orchestrator::{
    Agent, AnsweredBy, Check, Decision, Question, Report, Run, RunState, Size, Step, Task,
    TaskState, When,
};

const MINUTE: i64 = 60_000;

/// The states there is an example of.
pub const KINDS: [&str; 12] = [
    "planning", "plan", "main", "task", "finished", "morning", "limit", "failed", "paused",
    "tonight", "long", "empty",
];

pub fn rules() -> Vec<String> {
    [
        "Order is shared by checkout and receipts.",
        "Messages live in locales, in English and Arabic.",
        "Every change comes with a test.",
    ]
    .iter()
    .map(|rule| (*rule).to_owned())
    .collect()
}

fn agent(kind: &str, model: &str) -> Agent {
    Agent {
        kind: kind.to_owned(),
        model: Some(model.to_owned()),
    }
}

fn claude() -> Agent {
    agent("claude", "opus")
}

fn codex() -> Agent {
    agent("codex", "gpt-6-astra")
}

fn local() -> Agent {
    agent("local", "gemma4:12b")
}

fn task(id: &str, title: &str, agent: Agent, needs: &[&str], size: Size, state: TaskState) -> Task {
    Task {
        id: id.to_owned(),
        title: title.to_owned(),
        goal: format!("{title} works and is checked."),
        may_change: vec![format!("src/{id}.ts")],
        reads: Vec::new(),
        needs: needs.iter().map(|n| (*n).to_owned()).collect(),
        size,
        agent,
        state,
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
        role: Default::default(),
        trying: Default::default(),
        shots: Vec::new(),
    }
}

fn tasks(now: i64) -> Vec<Task> {
    use TaskState::Waiting;
    let mut tasks = vec![
        task(
            "stamps",
            "Stamp rules",
            claude(),
            &[],
            Size::Normal,
            Waiting,
        ),
        task(
            "lock",
            "Lock the card",
            codex(),
            &["stamps"],
            Size::Hard,
            Waiting,
        ),
        task(
            "tests",
            "Write the card tests",
            local(),
            &["stamps"],
            Size::Small,
            Waiting,
        ),
        task(
            "words",
            "Translate the messages",
            local(),
            &["tests"],
            Size::Small,
            Waiting,
        ),
        task(
            "shop",
            "Show the card at checkout",
            claude(),
            &["stamps"],
            Size::Normal,
            Waiting,
        ),
        task(
            "review",
            "Review everything",
            codex(),
            &["lock", "words", "shop"],
            Size::Hard,
            Waiting,
        ),
    ];
    let lock = &mut tasks[1];
    lock.goal = "Two tills must not add a stamp to the same card at once.".to_owned();
    lock.may_change = vec!["loyalty.ts".to_owned(), "card.ts".to_owned()];
    lock.reads = vec!["order.ts".to_owned(), "checkout.ts".to_owned()];
    lock.branch = Some("loyalty-lock".to_owned());
    lock.started = Some(now - 4 * MINUTE);
    lock.steps = vec![
        step("Read how stamps are added", true, Some(MINUTE)),
        step("Add the Card type", true, Some(MINUTE)),
        step("Lock the card while a stamp is added", false, None),
    ];
    tasks[2].started = Some(now - 2 * MINUTE);
    tasks[2].steps = vec![
        step("Write the tests", true, Some(MINUTE)),
        step("Run them", false, None),
    ];
    tasks
}

fn step(text: &str, done: bool, took: Option<i64>) -> Step {
    Step {
        text: text.to_owned(),
        done,
        took,
    }
}

fn question(id: &str, task: &str, text: &str, now: i64) -> Question {
    Question {
        id: id.to_owned(),
        task: Some(task.to_owned()),
        text: text.to_owned(),
        why: "The checkout task needs this and there is no rule for it yet. The others carry on meanwhile."
            .to_owned(),
        options: vec!["Shop database".to_owned(), "File per customer".to_owned()],
        for_person: true,
        asked: now - MINUTE,
        answer: None,
        allowed: None,
        answered_by: None,
        answered: None,
    }
}

fn answered(id: &str, task: &str, text: &str, why: &str, allowed: bool, now: i64) -> Question {
    Question {
        answer: Some(why.to_owned()),
        allowed: Some(allowed),
        answered_by: Some(AnsweredBy::Orchestrator),
        answered: Some(now - 5 * MINUTE),
        for_person: false,
        options: Vec::new(),
        why: String::new(),
        ..question(id, task, text, now - 6 * MINUTE)
    }
}

fn done(task: &mut Task, summary: &str) {
    task.state = TaskState::Done;
    task.summary = Some(summary.to_owned());
    task.checks = vec![
        check("Build", true, ""),
        check("Tests", true, "14 tests pass"),
    ];
}

fn check(name: &str, passed: bool, output: &str) -> Check {
    Check {
        name: name.to_owned(),
        passed,
        output: output.to_owned(),
    }
}

/// The example run of `kind` in `project`; none for "empty" and for a word that is no kind.
pub fn run(kind: &str, project: &str, now: i64) -> Option<Run> {
    if !KINDS.contains(&kind) || kind == "empty" {
        return None;
    }
    let mut run = Run {
        id: format!("example-{kind}"),
        project: project.to_owned(),
        goal: "Build the loyalty card end to end, with tests and Arabic messages.".to_owned(),
        when: When::Now,
        ask: true,
        planner: claude(),
        small: local(),
        hard: codex(),
        checks: vec!["Build".to_owned(), "Tests".to_owned()],
        state: RunState::Working,
        tasks: tasks(now),
        questions: Vec::new(),
        decisions: Vec::new(),
        worked: Vec::new(),
        session: None,
        branch: "orchestrator/loyalty-card".to_owned(),
        base: None,
        created: now - 26 * MINUTE,
        started: Some(now - 25 * MINUTE),
        ended: None,
        steps: Default::default(),
        round: 0,
        findings: Vec::new(),
        weeds: Vec::new(),
    };
    match kind {
        "planning" => {
            run.state = RunState::Planning;
            run.tasks = Vec::new();
            run.started = None;
        }
        "plan" => {
            run.state = RunState::NeedsApproval;
            run.started = None;
        }
        "tonight" => {
            run.state = RunState::Scheduled;
            run.when = When::Tonight;
            run.started = None;
        }
        "paused" => {
            working(&mut run, now);
            run.state = RunState::Paused;
        }
        "limit" => {
            working(&mut run, now);
            run.tasks[1].state = TaskState::Limited {
                until: Some(now + 80 * MINUTE),
            };
        }
        "failed" => {
            working(&mut run, now);
            let tests = &mut run.tasks[2];
            tests.state = TaskState::Failed;
            tests.attempts = 2;
            tests.checks = vec![
                check("Build", true, ""),
                check(
                    "Tests",
                    false,
                    "2 of 9 tests fail: stamps_expire, card_full",
                ),
            ];
        }
        "finished" => finished(&mut run, now),
        "morning" => morning(&mut run, now),
        "long" => long(&mut run),
        _ => {
            working(&mut run, now);
            run.tasks[4].state = TaskState::NeedsAnswer {
                question: "q-stamps".to_owned(),
            };
            run.questions = vec![
                answered(
                    "q-tests",
                    "tests",
                    "Can I write tests while Codex edits loyalty.ts?",
                    "Put them in a new file. Read loyalty.ts, do not change it.",
                    true,
                    now,
                ),
                answered(
                    "q-order",
                    "lock",
                    "Can I change the Order type?",
                    "Checkout and receipts both use it. Add a separate Card type.",
                    false,
                    now,
                ),
                question(
                    "q-stamps",
                    "shop",
                    "Keep stamps in the shop database, or in a file per customer?",
                    now,
                ),
            ];
        }
    }
    Some(run)
}

fn working(run: &mut Run, _now: i64) {
    done(
        &mut run.tasks[0],
        "Ten stamps make a free drink. Written as a project rule.",
    );
    run.tasks[1].state = TaskState::Working;
    run.tasks[2].state = TaskState::Working;
}

fn finished(run: &mut Run, now: i64) {
    let words = [
        "Ten stamps make a free drink.",
        "Two tills can no longer write the same card.",
        "Failed once, fixed by itself.",
        "12 messages in English and Arabic.",
        "The card shows under the total.",
        "Nothing else to fix.",
    ];
    for (task, summary) in run.tasks.iter_mut().zip(words) {
        done(task, summary);
    }
    run.state = RunState::Done;
    run.ended = Some(now);
    run.started = Some(now - 102 * MINUTE);
}

fn morning(run: &mut Run, now: i64) {
    finished(run, now);
    run.state = RunState::Working;
    run.when = When::Tonight;
    run.ended = None;
    run.started = Some(now - 450 * MINUTE);
    run.tasks[5].state = TaskState::NeedsAnswer {
        question: "q-expired".to_owned(),
    };
    run.tasks[5].summary = None;
    run.questions = vec![Question {
        options: vec!["Keep them".to_owned(), "Start again".to_owned()],
        why: "Five tasks are done. The last review needs this answer.".to_owned(),
        ..question(
            "q-expired",
            "review",
            "Should an expired card keep its stamps?",
            now,
        )
    }];
    run.decisions = vec![Decision {
        task: Some("shop".to_owned()),
        text: "the card shows under the total.".to_owned(),
        at: now - 60 * MINUTE,
    }];
    let stretch = |agent: &str, from: i64, to: i64| Report {
        agent: agent.to_owned(),
        from: now - (450 - from) * MINUTE,
        to: now - (450 - to) * MINUTE,
        waited: false,
    };
    run.worked = vec![
        stretch("claude", 0, 15),
        stretch("codex", 15, 140),
        stretch("codex", 290, 310),
        stretch("local", 310, 390),
        stretch("claude", 390, 420),
        stretch("codex", 420, 450),
    ];
}

fn long(run: &mut Run) {
    run.goal = "Build the loyalty card ".repeat(60);
    run.tasks = (0..40)
        .map(|at| {
            let mut task = task(
                &format!("t{at}"),
                &format!(
                    "{at}. تأكد من رسائل البطاقة and a very long name that goes on and on and on"
                ),
                claude(),
                &[],
                Size::Normal,
                TaskState::Waiting,
            );
            if at % 7 == 0 {
                task.state = TaskState::Done;
            }
            task
        })
        .collect();
}
