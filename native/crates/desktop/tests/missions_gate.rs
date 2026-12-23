//! Tests for the mission command gate and the Missions refresh throttle: what each command asks, and that nothing runs unconfirmed.

use std::time::{Duration, Instant};

use dawsha_desktop::missions_ui::gate::{
    ask_for, cancel, merge_ask, open, replan_ask, take_confirmed, Effect, MissionAction,
};
use dawsha_desktop::missions_ui::{refresh_due, REFRESH_EVERY};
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
fn stop_names_the_task_on_the_message_and_the_button_and_is_dangerous() {
    let m = mission(
        "running",
        vec![task("t1", "Add the badge\nDetails", None)],
        true,
    );
    let ask = ask_for(&m, MissionAction::Stop, 0).expect("an active worker can be stopped");
    assert_eq!(ask.label, "Stop worker on Add the badge");
    assert_eq!(ask.title, "Add the badge · Ship the badge");
    assert!(ask.danger);
    assert_eq!(
        ask.effect,
        Effect::Command(Command::Cancel {
            task: Some("t1".into())
        })
    );
    assert_eq!(ask.revision, 4);
}

#[test]
fn stop_is_not_offered_for_a_task_without_a_worker() {
    let m = mission("running", vec![task("t1", "Add the badge", None)], false);
    assert_eq!(ask_for(&m, MissionAction::Stop, 0), None);
    assert_eq!(ask_for(&m, MissionAction::Stop, 7), None);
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
fn start_without_commands_has_a_plain_label() {
    let m = mission("draft", vec![task("t1", "One", None)], false);
    let ask = ask_for(&m, MissionAction::Start, 0).expect("start");
    assert_eq!(ask.label, "Start Ship the badge");
    assert!(ask.commands.is_empty());
    assert!(!ask.body.ends_with("each result:"));
}

#[test]
fn pause_and_resume_ask_before_they_run() {
    let m = mission("running", vec![task("t1", "One", None)], false);
    let pause = ask_for(&m, MissionAction::Pause, 0).expect("pause");
    assert_eq!(pause.effect, Effect::Command(Command::Pause));
    assert_eq!(pause.label, "Pause Ship the badge");
    let resume = ask_for(&m, MissionAction::Resume, 0).expect("resume");
    assert_eq!(resume.effect, Effect::Command(Command::Resume));
    assert_eq!(resume.label, "Resume Ship the badge");
}

#[test]
fn the_list_is_read_at_once_then_again_after_the_throttle() {
    let now = Instant::now();
    assert!(refresh_due(None, now, false, false));
    let next = now + REFRESH_EVERY;
    assert!(!refresh_due(Some(next), now, false, false));
    assert!(refresh_due(Some(next), next, false, false));
    assert!(REFRESH_EVERY >= Duration::from_secs(1));
}

#[test]
fn a_read_in_flight_or_an_open_form_holds_the_list() {
    let now = Instant::now();
    assert!(!refresh_due(None, now, true, false));
    assert!(!refresh_due(None, now, false, true));
}

fn with_progress(
    mut m: MissionView,
    index: usize,
    state: &str,
    mutate: impl FnOnce(&mut TaskView),
) -> MissionView {
    if let Some(progress) = m.tasks.get_mut(index) {
        progress.state = state.into();
        mutate(progress);
    }
    m
}

#[test]
fn retry_is_asked_only_for_a_failed_task_and_runs_the_retry_command() {
    let m = with_progress(
        mission("paused", vec![task("t1", "Add the badge", None)], false),
        0,
        "failed",
        |_| {},
    );
    let ask = ask_for(&m, MissionAction::Retry, 0).expect("a failed task can be retried");
    assert_eq!(ask.label, "Retry Add the badge");
    assert_eq!(
        ask.body,
        "Queue another attempt using the approved file list and workers?"
    );
    assert_eq!(
        ask.effect,
        Effect::Command(Command::Retry { task: "t1".into() })
    );
    let queued = mission("paused", vec![task("t1", "Add the badge", None)], false);
    assert_eq!(ask_for(&queued, MissionAction::Retry, 0), None);
}

#[test]
fn recover_is_asked_only_for_an_interrupted_task() {
    let m = with_progress(
        mission("running", vec![task("t1", "Add the badge", None)], false),
        0,
        "work",
        |p| p.orphaned = true,
    );
    let ask = ask_for(&m, MissionAction::Recover, 0).expect("an interrupted task can be recovered");
    assert_eq!(ask.label, "Recover Add the badge");
    assert!(ask
        .body
        .starts_with("Only recover if you have confirmed the previous worker has stopped."));
    assert_eq!(
        ask.effect,
        Effect::Command(Command::Recover { task: "t1".into() })
    );
    let plain = mission("running", vec![task("t1", "Add the badge", None)], false);
    assert_eq!(ask_for(&plain, MissionAction::Recover, 0), None);
}

#[test]
fn handoff_names_the_worker_and_is_not_offered_for_a_finished_or_draft_task() {
    let m = mission("paused", vec![task("t1", "Add the badge", None)], false);
    let ask = ask_for(&m, MissionAction::Handoff(0), 0).expect("a waiting task can be handed off");
    assert_eq!(ask.label, "Hand off Add the badge");
    assert!(ask
        .body
        .starts_with("Send the task and its available checkpoint to "));
    assert!(ask.body.ends_with(" on its next run?"));
    assert_eq!(
        ask.effect,
        Effect::Command(Command::Handoff {
            task: "t1".into(),
            worker: "claude-implementer".into(),
        })
    );
    let draft = mission("draft", vec![task("t1", "Add the badge", None)], false);
    assert_eq!(ask_for(&draft, MissionAction::Handoff(0), 0), None);
    let finished = with_progress(
        mission("paused", vec![task("t1", "Add the badge", None)], false),
        0,
        "done",
        |_| {},
    );
    assert_eq!(ask_for(&finished, MissionAction::Handoff(0), 0), None);
    assert_eq!(ask_for(&m, MissionAction::Handoff(5), 0), None);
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

#[test]
fn a_replan_asks_with_the_mission_named() {
    let m = mission("paused", vec![task("t1", "Add the badge", None)], false);
    let ask = replan_ask(&m, &["t1".to_string()]);
    assert_eq!(ask.label, "Reset t1 in Ship the badge");
    assert!(ask.danger);
    assert_eq!(ask.effect, Effect::Replan);
}
