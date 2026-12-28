//! A made-up run in every state, so the screens can be tested and photographed without starting anything.

use dawsha_orchestrator::factory::{Finding, Found, Role, Shot, Steps, Trying, Weed};
use dawsha_orchestrator::{
    Agent, AnsweredBy, Check, Decision, Question, Report, Run, RunState, Size, Step, Task,
    TaskState, When,
};

const MINUTE: i64 = 60_000;

/// The states there is an example of.
pub const KINDS: [&str; 15] = [
    "planning", "plan", "main", "task", "finished", "morning", "limit", "failed", "paused",
    "tonight", "long", "empty", "line", "broke", "weeds",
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
        moves: Vec::new(),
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
        "line" => line(&mut run, now),
        "broke" => broke(&mut run, now),
        "weeds" => weeds(&mut run, now),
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

/// A made-up inbox, with one thing of every kind, a long title and an Arabic one.
pub fn inbox(project: &str) -> crate::inbox_items::InboxState {
    use crate::inbox_items::{InboxState, Item, Source};
    let other = "C:\\work\\ledger";
    let rows = [
        (Source::Broken, "Tests fail on main: receipt.test.ts", project, None, "20 min ago"),
        (Source::Broken, "Nightly build stopped at the installer", other, None, "today, 03:12"),
        (
            Source::Review,
            "Round the total before it is saved",
            project,
            Some("pull request 41"),
            "1 h ago",
        ),
        (
            Source::Review,
            "This list is empty on a new account, and the empty message is cut off when the window is narrow",
            other,
            Some("pull request 17"),
            "yesterday",
        ),
        (Source::Story, "Pay with a gift card", project, Some("story 1204"), "this sprint"),
        (
            Source::Story,
            "Export the month as a spreadsheet",
            other,
            Some("story 1188"),
            "this sprint",
        ),
        (
            Source::Note,
            "Card should show the shop name in Arabic too: اسم المتجر",
            project,
            None,
            "yesterday",
        ),
        (Source::Agent, "Receipt totals are rounded twice", project, None, "2 h ago"),
    ];
    let items: Vec<Item> = rows
        .into_iter()
        .enumerate()
        .map(|(at, (source, title, project, place, when))| Item {
            key: format!("example-{at}"),
            source,
            title: title.to_owned(),
            project: project.to_owned(),
            place: place.map(str::to_owned),
            when: when.to_owned(),
            detail: String::new(),
        })
        .collect();
    let picked = [0, 2, 6].into_iter().map(|at| format!("example-{at}"));
    InboxState {
        picked: picked.collect(),
        items,
        loading: false,
        problems: Vec::new(),
    }
}

/// A picture's made-up id: there is no file behind it, so the page draws its placeholder.
fn picture(at: usize) -> String {
    format!("exampleshot{at:09}")
}

fn shot(title: &str, at: usize, now: i64) -> Shot {
    Shot {
        title: title.to_owned(),
        worked: true,
        note: String::new(),
        picture: picture(at),
        at: now - MINUTE,
    }
}

/// Every step in use, with a task in each column.
fn line(run: &mut Run, now: i64) {
    run.goal = "Loyalty card, end to end".to_owned();
    run.steps = Steps {
        try_it: true,
        break_it: true,
        weed: false,
    };
    run.started = Some(now - 21 * MINUTE);
    let names = [
        "Stamp rules",
        "Lock the card",
        "Card tests",
        "Card in Arabic",
        "Card at checkout",
        "Card type",
    ];
    for (task, name) in run.tasks.iter_mut().zip(names) {
        task.title = name.to_owned();
        task.needs = Vec::new();
    }
    done(&mut run.tasks[0], "Ten stamps make a free drink.");
    run.tasks[0].trying = Trying::Done;
    run.tasks[1].state = TaskState::Working;
    run.tasks[2].state = TaskState::Checking;
    run.tasks[2].attempts = 2;
    run.tasks[2].steps = Vec::new();
    run.tasks[3].state = TaskState::Working;
    run.tasks[3].started = Some(now - 2 * MINUTE);
    run.tasks[3].steps = vec![
        step("Read the receipt", false, None),
        step("Mirror the card", false, None),
    ];
    run.tasks[4].state = TaskState::Checking;
    run.tasks[4].trying = Trying::Now;
    run.tasks[4].checks = vec![check("Build", true, ""), check("Tests", true, "")];
    run.tasks[4].shots = vec![shot("Add a stamp at checkout", 1, now)];
    done(&mut run.tasks[5], "A separate Card type.");
    run.tasks[5].agent = codex();
    run.tasks[5].trying = Trying::Skipped;
}

fn finding(id: &str, title: &str, what: &str, state: Found, now: i64) -> Finding {
    Finding {
        id: id.to_owned(),
        title: title.to_owned(),
        what: what.to_owned(),
        steps: String::new(),
        picture: None,
        state,
        round: 1,
        by: Some("break-1-a".to_owned()),
        about: None,
        fix: None,
        check: None,
        at: now - 5 * MINUTE,
    }
}

fn findings(now: i64) -> Vec<Finding> {
    let mut twice = finding(
        "f1",
        "Paying twice quickly adds two stamps",
        "Pressing Pay again before the first answer comes back counts the order twice.",
        Found::Fixed,
        now - MINUTE,
    );
    twice.steps =
        "Checkout, scan card, press Pay twice within half a second\nExpected 1 stamp, got 2"
            .to_owned();
    twice.about = Some("lock".to_owned());
    twice.check = Some("One stamp per order".to_owned());
    let mut edge = finding(
        "f2",
        "Arabic receipt runs past the edge",
        "The last line does not fit when the customer has a long name. Shown in the picture.",
        Found::Fixing,
        now,
    );
    edge.picture = Some(picture(9));
    edge.about = Some("words".to_owned());
    edge.fix = Some("fix-f2".to_owned());
    let offline = finding(
        "f3",
        "Card might be lost if the shop is offline",
        "The agent tried it three ways and the card was kept each time.",
        Found::NotShown,
        now - 2 * MINUTE,
    );
    vec![twice, edge, offline]
}

/// All tasks are in; two agents try to break the whole and one finding is being mended.
fn broke(run: &mut Run, now: i64) {
    line(run, now);
    for at in 0..run.tasks.len() {
        if run.tasks[at].state != TaskState::Done {
            done(&mut run.tasks[at], "Done and checked.");
        }
        run.tasks[at].trying = Trying::Done;
    }
    run.round = 1;
    run.findings = findings(now);
    let mut fix = task(
        "fix-f2",
        "Card in Arabic",
        local(),
        &[],
        Size::Normal,
        TaskState::Working,
    );
    fix.role = Role::Fix;
    fix.started = Some(now - 3 * MINUTE);
    run.tasks.push(fix);
    for (id, name, agent) in [
        ("break-1-a", "as a cashier in a hurry", claude()),
        ("break-1-b", "with wrong input", codex()),
    ] {
        let mut breaker = task(id, name, agent, &[], Size::Hard, TaskState::Done);
        breaker.role = Role::Break;
        breaker.may_change = Vec::new();
        breaker.started = Some(now - 11 * MINUTE);
        run.tasks.push(breaker);
    }
}

/// The morning after: pictures of the work, clean-ups to keep or drop, and a new check.
fn weeds(run: &mut Run, now: i64) {
    morning(run, now);
    run.goal = "Loyalty card, end to end".to_owned();
    run.state = RunState::Done;
    run.ended = Some(now - 200 * MINUTE);
    run.questions = Vec::new();
    done(&mut run.tasks[5], "Nothing else to fix.");
    run.steps = Steps {
        try_it: true,
        break_it: true,
        weed: true,
    };
    let seen = [
        "Add a stamp at checkout",
        "Tenth stamp gives a free drink",
        "Card keeps its stamps",
    ];
    for (at, title) in seen.into_iter().enumerate() {
        run.tasks[at].shots = vec![shot(title, at + 1, now)];
        run.tasks[at].trying = Trying::Done;
    }
    run.round = 2;
    run.findings = findings(now);
    run.findings.truncate(2);
    run.findings[1].state = Found::Fixed;
    run.decisions = vec![Decision {
        task: None,
        text: "Stamps are kept in the shop database.".to_owned(),
        at: now - 300 * MINUTE,
    }];
    let weed = |id: &str, title: &str, files: &[&str], removed: u32| Weed {
        id: id.to_owned(),
        title: title.to_owned(),
        files: files.iter().map(|file| (*file).to_owned()).collect(),
        added: 0,
        removed,
        commit: String::new(),
        state: Default::default(),
    };
    run.weeds = vec![
        weed(
            "w1",
            "Remove two helpers nobody uses",
            &["src/receipt.ts"],
            48,
        ),
        weed(
            "w2",
            "One price format in place of three",
            &["a.ts", "b.ts", "c.ts", "d.ts"],
            31,
        ),
        weed(
            "w3",
            "Test that never fails now checks the total",
            &["cart.test.ts"],
            0,
        ),
    ];
}
