//! Tests for the mission command gate and the Missions refresh throttle: what each command asks, and that nothing runs unconfirmed.

use dawsha_desktop::missions_ui::gate::{
    ask_for, cancel, merge_ask, open, take_confirmed, Effect, MissionAction,
};
use dawsha_missions::engine::Command;
use dawsha_missions::merge::TaskRefs;
use dawsha_missions::view::{MissionView, TaskView};
use dawsha_missions::{Autonomy, MissionTask, Plan, Worker};

fn task(id: &str, title: &str, verify: Option<&str>) -> MissionTask {
    MissionTask {
        id: id.into(),
        title: title.into(),
        milestone: "1. Setup".into(),
        repo: "/repo".into(),
        paths: vec!["a.txt".into()],
        needs: Vec::new(),
        tests: vec!["works".into()],
        minutes: 30,
        quota: 5,
        verify_command: verify.map(str::to_string),
    }
}

fn mission(status: &str, tasks: Vec<MissionTask>, active: bool) -> MissionView {
    let progress = tasks
        .iter()
        .map(|_| TaskView {
            state: "queued".into(),
            active,
            ..TaskView::default()
        })
        .collect();
    MissionView {
        id: "m1".into(),
        revision: 4,
        status: status.into(),
        plan: Plan {
            bases: None,
            title: "Ship the badge".into(),
            constraints: "Keep it small.".into(),
            tasks,
            workers: vec![Worker {
                id: "claude-implementer".into(),
                provider: "claude".into(),
                model: Some("sonnet".into()),
            }],
            reserve: 20,
            retries: 1,
            parallel: 1,
            autonomy: Autonomy::Step,
            allow_switch: None,
        },
        tasks: progress,
        waiting: None,
        events: Vec::new(),
    }
}

#[test]
fn stop_waits_for_confirmation_and_cancel_runs_nothing() {
    let m = mission("running", vec![task("t1", "Add the badge", None)], true);
    let mut slot = None;
    open(&mut slot, ask_for(&m, MissionAction::Stop, 0).expect("ask"));
    cancel(&mut slot);
    assert_eq!(take_confirmed(&mut slot), None);
}

#[test]
fn only_a_confirmed_question_hands_its_command_over_once() {
    let m = mission("running", vec![task("t1", "Add the badge", None)], true);
    let mut slot = None;
    assert_eq!(take_confirmed(&mut slot), None);
    open(&mut slot, ask_for(&m, MissionAction::Stop, 0).expect("ask"));
    let confirmed = take_confirmed(&mut slot).expect("confirmed");
    assert!(matches!(
        confirmed.effect,
        Effect::Command(Command::Cancel { .. })
    ));
    assert_eq!(take_confirmed(&mut slot), None);
}

#[test]
fn start_names_the_workers_and_counts_the_commands_it_will_run() {
    let tasks = vec![
        task("t1", "One", Some("cargo test")),
        task("t2", "Two", None),
        task("t3", "Three", Some("npm test")),
    ];
    let m = mission("draft", tasks, false);
    let ask = ask_for(&m, MissionAction::Start, 0).expect("start");
    assert_eq!(ask.effect, Effect::Command(Command::Approve));
    assert_eq!(ask.label, "Start Ship the badge and run 2 commands");
    assert!(ask.body.contains("Claude implementer · sonnet"));
    assert!(ask.body.ends_with("in a clean checkout of each result:"));
    assert_eq!(
        ask.commands,
        vec![
            ("t1".to_string(), "cargo test".to_string()),
            ("t3".to_string(), "npm test".to_string())
        ]
    );
    assert!(!ask.danger);
}

#[test]
fn a_merge_is_named_on_the_message_and_runs_only_when_confirmed() {
    let m = mission("paused", vec![task("t1", "Add the badge", None)], false);
    let refs = TaskRefs {
        repo: "/repo".into(),
        base: "base1".into(),
        checkpoint: "sha1".into(),
        branch: "mission/m1/t1".into(),
        task_id: "t1".into(),
    };
    let ask = merge_ask(&m, 0, refs.clone(), "main");
    assert_eq!(ask.title, "Merge Add the badge?");
    assert_eq!(ask.label, "Merge mission/m1/t1 into main");
    assert!(ask
        .body
        .starts_with("Merge mission/m1/t1 into main in your project?"));
    assert_eq!(ask.effect, Effect::Merge(refs));
    let mut slot = None;
    open(&mut slot, ask);
    cancel(&mut slot);
    assert_eq!(take_confirmed(&mut slot), None);
}
