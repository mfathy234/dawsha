//! Tests for the Missions board's pure rules: pills, task words, prerequisites, milestones, the next step and worker names.

use dawsha_desktop::missions_ui::board::*;
use dawsha_missions::view::{MissionView, TaskView};
use dawsha_missions::{Autonomy, MissionTask, Plan, Worker};

fn task(id: &str, milestone: &str, needs: &[&str], minutes: i64) -> MissionTask {
    MissionTask {
        id: id.into(),
        title: format!("Task {id}"),
        milestone: milestone.into(),
        repo: "/repo".into(),
        paths: vec!["a.txt".into()],
        needs: needs.iter().map(|s| s.to_string()).collect(),
        tests: vec!["works".into()],
        minutes,
        quota: 5,
        verify_command: None,
    }
}

pub fn view(status: &str, tasks: Vec<MissionTask>, progress: Vec<TaskView>) -> MissionView {
    MissionView {
        id: "m1".into(),
        revision: 1,
        status: status.into(),
        plan: Plan {
            bases: None,
            title: "Mission".into(),
            constraints: "Keep it small.".into(),
            tasks,
            workers: Vec::new(),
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

fn state(name: &str) -> TaskView {
    TaskView {
        state: name.into(),
        ..TaskView::default()
    }
}

#[test]
fn a_failed_task_makes_the_mission_read_as_paused() {
    let m = view(
        "running",
        vec![task("t1", "1. Setup", &[], 30)],
        vec![state("failed")],
    );
    assert_eq!(status_pill(&m).label, "Paused");
    assert_eq!(status_pill(&m).key, "paused");
}

#[test]
fn a_draft_shows_its_status_and_an_unknown_status_is_labelled_unknown() {
    let draft = view(
        "draft",
        vec![task("t1", "1. Setup", &[], 30)],
        vec![state("queued")],
    );
    assert_eq!(status_pill(&draft).label, "Draft");
    let odd = view(
        "mystery",
        vec![task("t1", "1. Setup", &[], 30)],
        vec![state("queued")],
    );
    assert_eq!(status_pill(&odd).label, "Unknown");
}

#[test]
fn task_words_follow_state_and_prerequisites() {
    let m = view(
        "running",
        vec![task("t1", "1", &[], 30), task("t2", "1", &["t1"], 30)],
        vec![state("queued"), state("queued")],
    );
    assert_eq!(task_word(&m, 0), "Ready");
    assert_eq!(task_word(&m, 1), "Waiting");
    assert_eq!(task_word(&m, 9), "Unknown");
}

#[test]
fn an_interrupted_task_beats_its_state() {
    let mut row = state("queued");
    row.orphaned = true;
    let m = view("running", vec![task("t1", "1", &[], 30)], vec![row]);
    assert_eq!(task_key(&m, 0), Some(TaskKey::Interrupted));
    assert_eq!(task_word(&m, 0), "Interrupted");
}

#[test]
fn a_draft_task_is_not_started_and_active_tasks_are_working() {
    let draft = view(
        "draft",
        vec![task("t1", "1", &[], 30)],
        vec![state("queued")],
    );
    assert_eq!(task_word(&draft, 0), "Not started");
    let mut row = state("queued");
    row.active = true;
    let running = view("running", vec![task("t1", "1", &[], 30)], vec![row]);
    assert_eq!(task_word(&running, 0), "Working");
}

#[test]
fn prerequisite_text_names_only_the_open_tasks() {
    let m = view(
        "running",
        vec![
            task("t1", "1", &[], 30),
            task("t2", "1", &[], 30),
            task("t3", "1", &["t1", "t2"], 30),
        ],
        vec![state("done"), state("queued"), state("queued")],
    );
    assert_eq!(prerequisite_text(&m, 0), "No prerequisites");
    assert_eq!(prerequisite_text(&m, 2), "After t1, t2, waiting for t2");
    let all_done = view(
        "running",
        vec![task("t1", "1", &[], 30), task("t2", "1", &["t1"], 30)],
        vec![state("done"), state("queued")],
    );
    assert_eq!(prerequisite_text(&all_done, 1), "After t1, all done");
}

#[test]
fn durations_read_in_minutes_or_hours() {
    assert_eq!(duration(45), "45 min");
    assert_eq!(duration(120), "2 h");
    assert_eq!(duration(90), "1.5 h");
}

#[test]
fn milestones_group_in_first_appearance_order_and_count_states() {
    let m = view(
        "running",
        vec![
            task("t1", "1. Setup", &[], 30),
            task("t2", "2. Build", &[], 60),
            task("t3", "1. Setup", &[], 15),
        ],
        vec![state("done"), state("review"), state("failed")],
    );
    let groups = milestones(&m);
    assert_eq!(groups.len(), 2);
    assert_eq!(groups[0].name, "1. Setup");
    assert_eq!(groups[0].indexes, vec![0, 2]);
    assert_eq!(groups[0].minutes, 45);
    assert_eq!((groups[0].done, groups[0].failed), (1, 1));
    assert_eq!(groups[1].review, 1);
}

#[test]
fn milestone_labels_drop_their_number_only_when_one_is_there() {
    assert_eq!(milestone_label("2. Build the form"), "Build the form");
    assert_eq!(milestone_label("3) Ship"), "Ship");
    assert_eq!(milestone_label("Setup"), "Setup");
    assert_eq!(milestone_label("Phase 2"), "Phase 2");
    assert_eq!(milestone_label("4. Ünïcode"), "Ünïcode");
    assert_eq!(milestone_label("4 Ünïcode"), "4 Ünïcode");
}

#[test]
fn the_review_tab_lists_only_tasks_waiting_for_review() {
    let m = view(
        "running",
        vec![task("t1", "1", &[], 30), task("t2", "1", &[], 30)],
        vec![state("review"), state("done")],
    );
    assert_eq!(review_indexes(&m), vec![0]);
}

#[test]
fn the_next_step_prefers_a_failed_task_then_the_waiting_note_then_a_draft() {
    let mut m = view(
        "running",
        vec![task("t1", "1", &[], 30)],
        vec![state("failed")],
    );
    m.waiting = Some("Waiting for quota.".into());
    let step = next_step(&m).expect("a failed task needs a decision");
    assert!(step.bad);
    assert_eq!(step.title, "A task needs a decision");
    assert!(step.text.contains("t1 failed"));

    m.tasks[0].state = "queued".into();
    assert_eq!(
        next_step(&m).map(|s| s.text),
        Some("Waiting for quota.".into())
    );

    m.waiting = None;
    m.status = "draft".into();
    let draft = next_step(&m).expect("a draft waits for approval");
    assert_eq!(draft.title, "Ready when you are");

    m.status = "complete".into();
    assert_eq!(next_step(&m), None);
}

#[test]
fn worker_names_use_the_preset_and_fall_back_to_the_provider() {
    let with_model = Worker {
        id: "claude-implementer".into(),
        provider: "claude".into(),
        model: Some("sonnet".into()),
    };
    assert_eq!(worker_name(&with_model), "Claude implementer · sonnet");
    let no_model = Worker {
        id: "codex-reviewer".into(),
        provider: "codex".into(),
        model: Some(String::new()),
    };
    assert_eq!(worker_name(&no_model), "Codex reviewer · codex");
    let unknown = Worker {
        id: "mystery".into(),
        provider: "agy".into(),
        model: None,
    };
    assert_eq!(worker_name(&unknown), "mystery · agy");
}

#[test]
fn task_headings_are_the_first_line_of_the_title() {
    assert_eq!(
        task_heading("  Add the button \nMore detail"),
        "Add the button"
    );
    assert_eq!(task_heading(""), "");
}
