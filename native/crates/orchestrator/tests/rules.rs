//! The rules that decide what may start, what happens to failed work, and what needs the person's word.

use chrono::FixedOffset;
use dawsha_orchestrator::ladder::Next;
use dawsha_orchestrator::plan::Draft;
use dawsha_orchestrator::questions::{self, Asked};
use dawsha_orchestrator::{flow, night, plan, schedule};
use dawsha_orchestrator::{Agent, AnsweredBy, Run, RunState, Setup, Size, TaskState, When};

fn agent(kind: &str) -> Agent {
    Agent {
        kind: kind.into(),
        model: None,
    }
}

fn run() -> Run {
    let setup = Setup {
        project: "C:/work/shop".into(),
        goal: "Add a loyalty card".into(),
        planner: agent("claude"),
        small: agent("claude"),
        hard: agent("codex"),
        checks: Vec::new(),
        when: When::Now,
        ask: true,
        steps: Default::default(),
    };
    flow::new_run(&setup, "r1", "dawsha/loyalty", 1).expect("a run")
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

#[test]
fn a_plan_waits_for_the_person_and_again_when_it_grows() {
    let planned = plan::set(&run(), &[draft("a", &["src/a"], &[])]).expect("a plan");
    assert_eq!(planned.state, RunState::NeedsApproval);
    assert!(schedule::startable(&planned, 2).is_empty());

    let approved = flow::approve(&planned, false, 2).expect("approved");
    assert_eq!(schedule::startable(&approved, 2), ["a"]);

    let same = plan::set(&approved, &[draft("a", &["src/a"], &[])]).expect("the same plan");
    assert_eq!(same.state, RunState::Working);
    let wider = plan::set(&approved, &[draft("a", &["src"], &[])]).expect("a wider plan");
    assert_eq!(wider.state, RunState::NeedsApproval);

    assert!(plan::set(&run(), &[draft("a", &["../x"], &[])]).is_err());
    assert!(plan::set(
        &run(),
        &[draft("a", &["a"], &["b"]), draft("b", &["b"], &["a"])]
    )
    .is_err());
}

#[test]
fn tasks_start_in_order_and_never_two_over_the_same_files() {
    let drafts = [
        draft("base", &["src/shared"], &[]),
        draft("overlaps", &["src/shared/one.rs"], &[]),
        draft("apart", &["docs"], &[]),
        draft("after", &["web"], &["base"]),
    ];
    let approved =
        flow::approve(&plan::set(&run(), &drafts).expect("a plan"), false, 2).expect("approved");
    assert_eq!(schedule::startable(&approved, 2), ["base", "apart"]);

    let working = flow::claim(&approved, "base", 3);
    assert_eq!(schedule::startable(&working, 3), ["apart"]);
    let done = flow::done(&working, "base", 4);
    assert_eq!(
        schedule::startable(&done, 4),
        ["overlaps", "apart", "after"]
    );
}

#[test]
fn a_failed_round_goes_back_once_then_to_the_hard_agent_then_to_the_person() {
    let drafts = [draft("a", &["src"], &[])];
    let approved =
        flow::approve(&plan::set(&run(), &drafts).expect("a plan"), false, 2).expect("approved");
    let working = flow::claim(&approved, "a", 3);

    let (second, next) = flow::failed_round(&working, "a", 4);
    assert_eq!(next, Next::SameAgain);
    assert_eq!(
        second.task("a").map(|t| t.agent.kind.as_str()),
        Some("claude")
    );
    let (third, next) = flow::failed_round(&second, "a", 5);
    assert_eq!(next, Next::Harder);
    assert_eq!(
        third.task("a").map(|t| t.agent.kind.as_str()),
        Some("codex")
    );
    let (last, next) = flow::failed_round(&third, "a", 6);
    assert_eq!(next, Next::GiveUp);
    assert_eq!(
        last.task("a").map(|t| t.state.clone()),
        Some(TaskState::Failed)
    );
}

#[test]
fn the_night_runs_from_eleven_to_seven_across_midnight() {
    let zone = FixedOffset::east_opt(3 * 3600).expect("a zone");
    let open = |hour: i64, minute: i64| {
        // 1970-01-02, as the zone's own clock shows it.
        let local = 86_400 + hour * 3600 + minute * 60;
        night::open((local - 3 * 3600) * 1000, &zone)
    };
    assert!(!open(22, 59));
    assert!(open(23, 0));
    assert!(open(0, 30));
    assert!(open(6, 59));
    assert!(!open(7, 0));
}

fn agreed(tasks: &[Draft]) -> Run {
    flow::approve(&plan::set(&run(), tasks).expect("a plan"), false, 2).expect("approved")
}

#[test]
fn a_task_that_left_waiting_keeps_its_definition_and_its_state() {
    let drafts = [draft("a", &["src"], &[])];
    let approved = agreed(&drafts);
    // Claimed, with its worktree still being made.
    let claimed = flow::claim(&approved, "a", 3);
    assert!(plan::set(&claimed, &[draft("a", &["src", "secrets"], &[])]).is_err());

    let stopped = flow::stop_task(&claimed, "a", 4).expect("stopped");
    let again = plan::set(&stopped, &drafts).expect("the same plan");
    assert_eq!(
        again.task("a").map(|t| t.state.clone()),
        Some(TaskState::Stopped)
    );
    assert!(schedule::startable(&again, 5).is_empty());

    let wider = plan::set(&approved, &[draft("a", &["src", "web"], &[])]).expect("a wider plan");
    assert_ne!(plan::revision(&wider), plan::revision(&approved));
}

#[test]
fn waiting_for_a_limit_keeps_one_of_the_three_places() {
    let drafts = ["a", "b", "c", "d"].map(|id| draft(id, &[id], &[]));
    let working = ["a", "b", "c"]
        .iter()
        .fold(agreed(&drafts), |run, id| flow::claim(&run, id, 3));
    let limited = flow::limited(&working, "a", None, 4);
    assert!(schedule::startable(&limited, 5).is_empty());
    assert!(matches!(
        limited.task("a").map(|t| t.state.clone()),
        Some(TaskState::Limited { until: Some(_) })
    ));
}

#[test]
fn only_the_persons_yes_adds_a_file_to_a_task() {
    let working = flow::claim(&agreed(&[draft("a", &["src"], &[])]), "a", 3);
    let files = ["web/app.js".to_string()];
    let asked = Asked {
        task: Some("a"),
        text: "May I?",
        files: &files,
        ..Asked::default()
    };
    let (asked, id) = questions::ask(&working, &asked, 4).expect("asked");
    let by_planner = questions::answer(&asked, &id, "Yes", Some(true), AnsweredBy::Orchestrator, 5);
    assert!(by_planner.is_err());
    let yes =
        questions::answer(&asked, &id, "Yes", Some(true), AnsweredBy::Person, 5).expect("answered");
    assert_eq!(
        yes.task("a").map(|t| t.may_change.clone()),
        Some(vec!["src".to_string(), "web/app.js".to_string()])
    );
    assert_eq!(yes.decisions.len(), 1);
}

#[test]
fn a_long_question_and_its_answer_still_become_a_rule() {
    let rule = dawsha_orchestrator::rules::learnt(&"why ".repeat(200), "Round to two decimals");
    assert!(rule.ends_with("… Round to two decimals"), "{rule}");
    let rules = dawsha_orchestrator::rules::Rules::default();
    let kept = rules.added("C:/shop", &rule).expect("it fits");
    assert_eq!(kept.of("C:/shop"), [rule]);
}
