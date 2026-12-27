//! The steps after building: trying, breaking, fixing inside the agreed files, and what an old run file still reads as.

use dawsha_orchestrator::factory::{Found, Role, Steps, Trying, BREAKERS, ROUNDS_MAX};
use dawsha_orchestrator::plan::Draft;
use dawsha_orchestrator::steps::{self, Said, Tried};
use dawsha_orchestrator::store::{shot_file, Store};
use dawsha_orchestrator::{flow, plan, prompts, schedule};
use dawsha_orchestrator::{Agent, Run, RunState, Setup, Size, Task, TaskState, When};

fn agent(kind: &str) -> Agent {
    Agent {
        kind: kind.into(),
        model: None,
    }
}

fn draft(id: &str, may_change: &[&str], needs: &[&str]) -> Draft {
    Draft {
        id: id.into(),
        title: id.into(),
        goal: format!("{id} is there"),
        may_change: may_change.iter().map(|p| (*p).to_string()).collect(),
        reads: Vec::new(),
        needs: needs.iter().map(|p| (*p).to_string()).collect(),
        size: Size::Normal,
    }
}

/// An agreed run of two tasks that is tried and broken before the person sees it.
fn agreed() -> Run {
    let setup = Setup {
        project: "C:/work/shop".into(),
        goal: "Add a loyalty card".into(),
        planner: agent("claude"),
        small: agent("claude"),
        hard: agent("codex"),
        checks: Vec::new(),
        when: When::Now,
        ask: true,
        steps: Steps {
            try_it: true,
            break_it: true,
            weed: false,
        },
    };
    let run = flow::new_run(&setup, "r1", "dawsha/loyalty", 1).expect("a run");
    let drafts = [draft("a", &["src/a"], &[]), draft("b", &["src/b"], &[])];
    let planned = plan::set(&run, &drafts).expect("a plan");
    flow::approve(&planned, false, 2).expect("approved")
}

fn finish(run: &Run, id: &str) -> Run {
    flow::done(&flow::claim(run, id, 3), id, 4)
}

fn breakers(run: &Run) -> Vec<String> {
    let waiting = |t: &&dawsha_orchestrator::Task| t.role == Role::Break && steps::live(t);
    run.tasks
        .iter()
        .filter(waiting)
        .map(|t| t.id.clone())
        .collect()
}

fn said<'a>(title: &'a str, shown: bool, about: Option<&'a str>) -> Said<'a> {
    Said {
        title,
        what: "Two stamps for one order",
        steps: "Press Pay twice",
        shown,
        picture: None,
        about,
    }
}

#[test]
fn built_tried_broken_fixed_and_done_when_a_round_finds_nothing() {
    let run = agreed();
    let revision = plan::revision(&run);

    // A task whose checks passed is tried in the app before it is merged.
    let trying = steps::try_now(&flow::claim(&run, "a", 3), "a");
    let shown = Tried {
        title: "Card shows a stamp",
        worked: true,
        note: "",
        picture: Some("abcdefghij0123456789"),
    };
    let (kept, _) = steps::tried(&trying, "a", &shown, 4).expect("kept");
    let tried = steps::try_ended(&kept, "a", Trying::Done);
    assert_eq!(tried.task("a").map(|t| t.shots.len()), Some(1));

    let built = finish(&flow::done(&tried, "a", 5), "b");
    assert_eq!(
        built.state,
        RunState::Working,
        "not done before it was broken"
    );
    assert_eq!((built.round, built.progress()), (1, (2, 2)));
    let first = breakers(&built);
    assert_eq!(first, ["break-1-a", "break-1-b"]);
    assert_eq!(schedule::startable(&built, 6), first);
    // The agent that wrote the work breaks it last.
    assert_eq!(
        built.task("break-1-a").map(|t| t.agent.kind.as_str()),
        Some("codex")
    );

    let at_it = flow::claim(&flow::claim(&built, &first[0], 6), &first[1], 6);
    let (found, id) = steps::found(&at_it, &first[0], &said("Double stamp", true, Some("a")), 7)
        .expect("a finding");
    assert_eq!(id.as_deref(), Some("f1"));
    let (found, again) =
        steps::found(&found, &first[1], &said("double stamp", true, None), 7).expect("known");
    assert_eq!(again, None, "the same finding is listed once");
    let (found, _) =
        steps::found(&found, &first[1], &said("Maybe slow", false, None), 7).expect("a guess");
    assert!(steps::found(&found, "a", &said("By a builder", true, None), 7).is_err());

    let fixing = finish(&finish(&found, &first[0]), &first[1]);
    let fix = fixing.task("fix-f1").expect("a fix for what was shown");
    assert_eq!(
        (fix.role, fix.may_change.clone()),
        (Role::Fix, vec!["src/a".to_string(), "src/b".to_string()]),
        "every file of the agreed plan: its test may stand in another task's file"
    );
    assert_eq!(fixing.findings[0].state, Found::Fixing);
    assert_eq!(fixing.findings[1].state, Found::NotShown);
    assert_eq!(
        fixing.tasks.iter().filter(|t| t.role == Role::Fix).count(),
        1
    );
    assert_eq!(
        plan::revision(&fixing),
        revision,
        "what the person agreed to is as it was"
    );

    let second = finish(&fixing, "fix-f1");
    assert_eq!((second.round, second.state), (2, RunState::Working));
    let quiet = breakers(&second)
        .iter()
        .fold(second.clone(), |run, id| finish(&run, id));
    assert_eq!(quiet.state, RunState::Done);
    assert_eq!(quiet.round, 2);
    assert_eq!(quiet.findings[0].state, Found::Fixed);
    assert_eq!(quiet.progress(), (2, 2));
}

#[test]
fn a_fix_gets_no_file_outside_the_plan_and_the_planner_cannot_touch_what_dawsha_added() {
    let built = finish(&finish(&agreed(), "a"), "b");
    let ids = breakers(&built);
    let at_it = flow::claim(&built, &ids[0], 6);
    let (found, _) = steps::found(
        &at_it,
        &ids[0],
        &said("Crash on empty", true, Some("nope")),
        7,
    )
    .expect("one");
    // One breaker is stopped, the other fails: neither holds the run.
    let stopped = flow::stop_task(&found, &ids[0], 8).expect("stopped");
    let failed = flow::stopped(&stopped, &ids[1], "Its session was closed.", 8);
    let fixing = flow::settle(&failed, 9);
    let fix = fixing.task("fix-f1").expect("a fix");
    assert_eq!(
        fix.may_change,
        ["src/a", "src/b"],
        "the agreed lists, never more"
    );

    let plan_of = |more: &[Draft]| {
        let mut drafts = vec![draft("a", &["src/a"], &[]), draft("b", &["src/b"], &[])];
        drafts.extend_from_slice(more);
        plan::set(&fixing, &drafts)
    };
    assert!(plan_of(&[draft("fix-f1", &["src", "secrets"], &[])]).is_err());
    assert!(plan_of(&[draft("c", &["src/c"], &["fix-f1"])]).is_err());
    let same = plan_of(&[]).expect("the same plan");
    assert_eq!(same.state, RunState::Working, "nothing to agree to again");
    assert!(same.task("fix-f1").is_some() && same.task(&ids[0]).is_some());
    assert_eq!(
        same.task("fix-f1").map(|t| t.may_change.clone()),
        Some(fix.may_change.clone())
    );

    // A fix that fails for good leaves its finding for the person, and the rounds end at their limit.
    let mut run = flow::stopped(&flow::claim(&fixing, "fix-f1", 9), "fix-f1", "gone", 10);
    for _ in 0..10 {
        run = flow::settle(&run, 11);
        let open = breakers(&run);
        let Some(id) = open.first() else { break };
        let claimed = flow::claim(&run, id, 11);
        let title = format!("Problem {}", run.findings.len());
        let (next, _) = steps::found(&claimed, id, &said(&title, false, None), 12).expect("noted");
        run = open.iter().fold(next, |run, id| finish(&run, id));
    }
    assert_eq!(run.state, RunState::Done);
    assert!(run.round <= ROUNDS_MAX);
    assert_eq!(run.findings[0].state, Found::Left);
    let all = run.tasks.iter().filter(|t| t.role == Role::Break).count();
    assert_eq!(all, BREAKERS * run.round as usize);
}

#[test]
fn a_run_saved_before_these_steps_still_loads_and_bad_names_are_dropped() {
    let folder = std::env::temp_dir().join(format!("dawsha-steps-{}", std::process::id()));
    let _ = std::fs::remove_dir_all(&folder);
    std::fs::create_dir_all(&folder).expect("a folder");
    let old = r#"{
        "id": "old1", "project": "C:/work/shop", "goal": "Add a loyalty card", "when": "now", "ask": true,
        "planner": {"kind": "claude"}, "small": {"kind": "claude"}, "hard": {"kind": "codex"},
        "checks": [], "state": "working", "branch": "dawsha/loyalty", "created": 1,
        "tasks": [{"id": "a", "title": "A", "goal": "g", "mayChange": ["src/a"], "state": {"at": "done"}}]
    }"#;
    std::fs::write(folder.join("run-old1.json"), old).expect("written");
    let new = r#"{
        "id": "new1", "project": "C:/work/shop", "goal": "g", "planner": {"kind": "claude"},
        "small": {"kind": "claude"}, "hard": {"kind": "codex"}, "state": "done", "branch": "dawsha/g",
        "created": 2, "round": 99,
        "tasks": [{"id": "a", "state": {"at": "done"}, "trying": "done",
            "shots": [{"title": "T", "worked": true, "picture": "../../secrets"}]}],
        "findings": [{"id": "f1", "title": "F", "picture": "..\\x", "fix": "a/../b"},
                     {"id": "../f2", "title": "G"}],
        "weeds": [{"id": "w1", "title": "W", "commit": "--upload-pack=x", "files": ["../x"]}]
    }"#;
    std::fs::write(folder.join("run-new1.json"), new).expect("written");

    let loaded = Store::new(folder.clone()).load();
    assert!(loaded.problems.is_empty(), "{:?}", loaded.problems);
    let old = &loaded.runs[0];
    assert_eq!(
        (old.id.as_str(), old.round, old.steps),
        ("old1", 0, Steps::default())
    );
    assert_eq!(old.tasks[0].role, Role::Build);
    assert_eq!(
        flow::settle(old, 5).state,
        RunState::Done,
        "an old run ends as it always did"
    );

    let new = &loaded.runs[1];
    assert_eq!(new.round, ROUNDS_MAX);
    assert_eq!(new.tasks[0].shots[0].picture, "");
    assert_eq!(new.findings.len(), 1);
    assert_eq!(
        (new.findings[0].picture.clone(), new.findings[0].fix.clone()),
        (None, None)
    );
    assert!(
        new.weeds.is_empty(),
        "a commit that is no commit is never given to git"
    );

    assert!(shot_file(&folder, "new1", "abcdefghij0123456789").is_some());
    assert_eq!(shot_file(&folder, "new1", "../../../etc/passwd00"), None);
    assert_eq!(shot_file(&folder, "..", "abcdefghij0123456789"), None);
    assert_eq!(new.tasks[0].state, TaskState::Done);
    let _ = std::fs::remove_dir_all(&folder);
}

#[test]
fn every_agent_is_told_to_stop_only_its_own_programs() {
    let run = agreed();
    for role in [Role::Build, Role::Fix, Role::Break, Role::Weed] {
        let task = Task {
            role,
            ..run.tasks[0].clone()
        };
        assert!(prompts::task(&run, &task, &[], None).contains(prompts::OWN_PROGRAMS));
    }
    assert!(prompts::try_it().contains(prompts::OWN_PROGRAMS));
}

#[test]
fn a_restart_starts_what_dawsha_added_again_and_leaves_a_planned_task_to_the_person() {
    let built = finish(&finish(&agreed(), "a"), "b");
    let ids = breakers(&built);
    let at_it = flow::in_session(&flow::claim(&built, &ids[0], 6), &ids[0], "3:1");
    let after = flow::settle(&flow::recover(&at_it, |_| false, 7), 8);
    assert_eq!(after.state, RunState::Working, "not done unbroken");
    assert_eq!(schedule::startable(&after, 9), ids);

    let planned = flow::in_session(&flow::claim(&agreed(), "a", 6), "a", "2:1");
    let after = flow::settle(&flow::recover(&planned, |_| false, 7), 8);
    assert_eq!(
        after.task("a").map(|task| task.state.clone()),
        Some(TaskState::Stopped)
    );
}
