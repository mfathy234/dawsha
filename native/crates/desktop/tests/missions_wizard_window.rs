//! Window-message tests for the New mission form: nothing is saved or lost without being asked for.

use dawsha_desktop::app::{update, App, Msg, WizardMsg};
use dawsha_desktop::missions_ui::gate::Effect;
use dawsha_desktop::missions_ui::steps::{check_selection, inspect};
use dawsha_desktop::missions_ui::wizard::{Inspected, WizardState};
use dawsha_desktop::settings::Settings;
use dawsha_missions::view::{MissionView, TaskView};
use dawsha_missions::{Autonomy, MissionTask, Plan, Worker};
use iced::widget::text_editor;

fn repository(path: &std::path::Path) {
    std::fs::create_dir_all(path).expect("repository folder");
    let init = std::process::Command::new("git")
        .args(["init", "-q"])
        .current_dir(path)
        .status()
        .expect("git is available");
    assert!(init.success());
}

fn commit(path: &std::path::Path) {
    let add = std::process::Command::new("git")
        .args(["add", "."])
        .current_dir(path)
        .status()
        .expect("git add");
    assert!(add.success());
    let commit = std::process::Command::new("git")
        .args([
            "-c",
            "user.name=Dawsha Test",
            "-c",
            "user.email=test@example.invalid",
            "commit",
            "-qm",
            "initial",
        ])
        .current_dir(path)
        .status()
        .expect("git commit");
    assert!(commit.success());
}

#[test]
fn reading_the_repositories_drafts_tasks_without_saving() {
    let root = std::env::temp_dir().join(format!("dawsha-wizard-window-{}", std::process::id()));
    let first = root.join("first");
    repository(&first);
    std::fs::write(first.join("README.md"), "# Arabic\nمرحبا\n").expect("tracked source file");
    commit(&first);

    let folders = vec![first.to_string_lossy().into_owned()];
    let found = inspect(&folders, "# Deliver\n- Update README.md", "", false).expect("analysis");
    assert_eq!(found.draft.expect("draft").tasks.len(), 1);
    assert_eq!(std::fs::read_dir(&root).expect("root remains").count(), 1);

    let _ = std::fs::remove_dir_all(root);
}

#[test]
fn an_unlisted_repository_is_refused_before_it_is_read() {
    let mut state = WizardState::new(&[]);
    state.selected = vec!["C:/outside".into()];
    assert!(check_selection(&state, &["C:/recent".into()]).is_err());
}

fn type_goal(app: &mut App, text: &str) {
    for c in text.chars() {
        let _ = update(
            app,
            Msg::MissionGoal(text_editor::Action::Edit(text_editor::Edit::Insert(c))),
        );
    }
}

fn source(app: &App) -> &str {
    app.missions
        .wizard
        .as_ref()
        .expect("wizard")
        .source
        .trim_end()
}

#[test]
fn an_analysis_of_a_closed_form_is_ignored() {
    let mut app = App::new(None, String::new(), Settings::default());
    let _ = update(&mut app, Msg::NewMission);
    let _task = update(&mut app, Msg::AnalyzeMission);
    let old = app.missions.analysis_serial;
    let _ = update(&mut app, Msg::CancelNewMission);
    let _ = update(&mut app, Msg::NewMission);
    let late = Inspected {
        repos: Vec::new(),
        draft: None,
        fingerprint: "old".into(),
    };
    let _ = update(&mut app, Msg::MissionAnalyzed(old, Ok(late)));
    assert_eq!(app.missions.wizard.as_ref().expect("wizard").step, 0);
}

#[test]
fn closing_a_form_with_work_in_it_asks_first() {
    let mut app = App::new(None, String::new(), Settings::default());
    let _ = update(&mut app, Msg::NewMission);
    type_goal(&mut app, "my own words");
    let _ = update(&mut app, Msg::CancelNewMission);
    assert_eq!(source(&app), "my own words");
    let effect = app.missions.ask.as_ref().map(|ask| ask.effect.clone());
    assert_eq!(effect, Some(Effect::Discard));
    let _ = update(&mut app, Msg::ConfirmMissionAsk);
    assert!(app.missions.wizard.is_none());
}

#[test]
fn removing_a_task_asks_first() {
    let mut app = App::new(None, String::new(), Settings::default());
    let _ = update(&mut app, Msg::NewMission);
    if let Some(wizard) = app.missions.wizard.as_mut() {
        wizard.plan.tasks = saved_mission().plan.tasks;
        // The first task is needed by the second, so only the second can go.
        wizard.task = 1;
    }
    let _ = update(&mut app, Msg::Wizard(WizardMsg::RemoveTask));
    assert_eq!(
        app.missions
            .wizard
            .as_ref()
            .expect("wizard")
            .plan
            .tasks
            .len(),
        2
    );
    assert!(app.missions.ask.is_some());
}

fn saved_mission() -> MissionView {
    MissionView {
        id: "saved-1".into(),
        revision: 1,
        status: "paused".into(),
        plan: Plan {
            bases: None,
            title: "Ship the feature".into(),
            constraints: String::new(),
            tasks: vec![
                MissionTask {
                    id: "t1".into(),
                    title: "Keep completed setup".into(),
                    milestone: "Setup".into(),
                    repo: "C:/repo".into(),
                    paths: vec!["setup.rs".into()],
                    needs: Vec::new(),
                    tests: vec!["Setup remains valid".into()],
                    minutes: 15,
                    quota: 5,
                    verify_command: None,
                },
                MissionTask {
                    id: "t2".into(),
                    title: "Finish the Arabic screen".into(),
                    milestone: "Screen".into(),
                    repo: "C:/repo".into(),
                    paths: vec!["screen.rs".into()],
                    needs: vec!["t1".into()],
                    tests: vec!["Renders مرحبا".into()],
                    minutes: 15,
                    quota: 5,
                    verify_command: None,
                },
            ],
            workers: vec![Worker {
                id: "claude-implementer".into(),
                provider: "claude".into(),
                model: Some("sonnet".into()),
            }],
            reserve: 20,
            retries: 1,
            parallel: 1,
            autonomy: Autonomy::Step,
            allow_switch: Some(false),
        },
        tasks: vec![
            TaskView {
                state: "done".into(),
                ..TaskView::default()
            },
            TaskView {
                state: "ready".into(),
                ..TaskView::default()
            },
        ],
        waiting: None,
        events: Vec::new(),
    }
}

#[test]
fn loading_a_saved_mission_adds_its_unfinished_work_under_what_was_typed() {
    let mut app = App::new(None, String::new(), Settings::default());
    app.missions.missions.push(saved_mission());
    let _ = update(&mut app, Msg::NewMission);
    type_goal(&mut app, "my own words");
    let _ = update(&mut app, Msg::LoadSavedMission("saved-1".into()));
    let goal = source(&app);
    assert!(goal.starts_with("my own words"));
    assert!(goal.contains("Finish the Arabic screen"));
    assert!(!goal.contains("Keep completed setup"));
    assert_eq!(app.missions.missions[0].plan.tasks.len(), 2);
}
