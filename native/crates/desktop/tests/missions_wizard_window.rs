//! Window-message tests for the mission wizard's Analyze step and saved-draft flow.

use dawsha_desktop::app::{update, App, Msg};
use dawsha_desktop::missions_ui::wizard::{inspect_repositories, WizardDraft};
use dawsha_desktop::settings::Settings;
use dawsha_missions::planning::Analysis;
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
fn analyze_previews_tasks_across_up_to_ten_repositories_without_saving() {
    let root = std::env::temp_dir().join(format!("dawsha-wizard-window-{}", std::process::id()));
    let first = root.join("first");
    let second = root.join("second");
    repository(&first);
    repository(&second);
    std::fs::write(first.join("README.md"), "# Arabic\nمرحبا\n").expect("tracked source file");
    std::fs::write(second.join("src.rs"), "pub fn second() {}\n").expect("tracked source file");
    commit(&first);
    commit(&second);

    let folders = vec![
        first.to_string_lossy().into_owned(),
        second.to_string_lossy().into_owned(),
    ];
    let draft = WizardDraft {
        goal: "# Deliver\n- Update README.md\n- Update src.rs".into(),
        folder: Some(folders[0].clone()),
        repositories: folders.clone(),
        agent: "claude".into(),
        cap: 1,
    };

    let preview = inspect_repositories(&draft, &folders).expect("analysis preview");
    assert_eq!(preview.tasks.len(), 2);
    assert!(preview.tasks.iter().all(|task| !task.repo.is_empty()));
    assert_eq!(std::fs::read_dir(&root).expect("root remains").count(), 2);

    let _ = std::fs::remove_dir_all(root);
}

#[test]
fn analyze_refuses_more_than_ten_or_unlisted_repositories() {
    let too_many = WizardDraft {
        goal: "Add a task".into(),
        repositories: (0..11).map(|index| format!("C:/repo/{index}")).collect(),
        ..WizardDraft::default()
    };
    assert_eq!(
        inspect_repositories(&too_many, &too_many.repositories),
        Err("Choose one to ten repositories.".into())
    );

    let outside = WizardDraft {
        goal: "Add a task".into(),
        repositories: vec!["C:/outside".into()],
        ..WizardDraft::default()
    };
    assert_eq!(
        inspect_repositories(&outside, &["C:/recent".into()]),
        Err("Choose each repository from the recent folders only once.".into())
    );
}

#[test]
fn the_window_keeps_analysis_as_a_preview_until_save_is_requested() {
    let folder = std::env::temp_dir().join(format!("dawsha-wizard-state-{}", std::process::id()));
    let folder_text = folder.to_string_lossy().into_owned();
    let settings = Settings {
        recent_folders: vec![folder_text.clone()],
        ..Settings::default()
    };
    let mut app = App::new(None, String::new(), settings);
    let _ = update(&mut app, Msg::NewMission);
    if let Some(wizard) = app.missions.wizard.as_mut() {
        wizard.draft.goal = "المهمة".into();
        wizard.draft.repositories = vec![folder_text];
    }
    let preview = Analysis {
        title: "المهمة".into(),
        tasks: Vec::new(),
        questions: vec!["Review the repository scope".into()],
        constraints: String::new(),
    };
    let _task = update(&mut app, Msg::AnalyzeMission);
    let run = app.missions.analysis_serial;
    let _ = update(&mut app, Msg::MissionAnalyzed(run, Ok(preview.clone())));
    assert_eq!(
        app.missions
            .wizard
            .as_ref()
            .and_then(|wizard| wizard.analysis.as_ref()),
        Some(&preview)
    );
    assert!(
        !folder.exists(),
        "Analyze must not save a mission or create repository data"
    );
    let _view = dawsha_desktop::view::view(&app, iced::window::Id::unique());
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
fn loading_a_saved_mission_puts_only_unfinished_work_in_the_goal_editor() {
    let mut app = App::new(None, String::new(), Settings::default());
    app.missions.missions.push(saved_mission());
    let _ = update(&mut app, Msg::NewMission);
    let _ = update(&mut app, Msg::LoadSavedMission("saved-1".into()));
    let goal = app.missions.goal.text();
    assert!(goal.contains("Finish the Arabic screen"));
    assert!(goal.contains("Renders مرحبا"));
    assert!(!goal.contains("Keep completed setup"));
    assert_eq!(app.missions.missions[0].plan.tasks.len(), 2);
}

fn repo_settings(name: &str) -> (Settings, std::path::PathBuf) {
    let folder = std::env::temp_dir().join(format!("dawsha-wizard-{name}-{}", std::process::id()));
    let settings = Settings {
        recent_folders: vec![folder.to_string_lossy().into_owned()],
        ..Settings::default()
    };
    (settings, folder)
}

fn type_goal(app: &mut App, text: &str) {
    for c in text.chars() {
        let _ = update(
            app,
            Msg::MissionGoal(text_editor::Action::Edit(text_editor::Edit::Insert(c))),
        );
    }
}

fn preview_of(title: &str) -> Analysis {
    Analysis {
        title: title.into(),
        tasks: Vec::new(),
        questions: Vec::new(),
        constraints: String::new(),
    }
}

#[test]
fn typing_while_analyze_runs_keeps_the_draft_in_step_and_drops_the_analysis() {
    let (settings, _) = repo_settings("typing");
    let mut app = App::new(None, String::new(), settings);
    let _ = update(&mut app, Msg::NewMission);
    type_goal(&mut app, "one");
    let _task = update(&mut app, Msg::AnalyzeMission);
    type_goal(&mut app, " two");
    let wizard = app.missions.wizard.as_ref().expect("wizard");
    assert_eq!(wizard.draft.goal.trim_end(), "one two");
    assert!(!wizard.analyzing, "the running analysis was dropped");
}

#[test]
fn an_analysis_of_a_closed_wizard_is_ignored() {
    let (settings, _) = repo_settings("stale");
    let mut app = App::new(None, String::new(), settings);
    let _ = update(&mut app, Msg::NewMission);
    type_goal(&mut app, "one");
    let _task = update(&mut app, Msg::AnalyzeMission);
    let old = app.missions.analysis_serial;
    let _ = update(&mut app, Msg::CancelNewMission);
    let _ = update(&mut app, Msg::NewMission);
    type_goal(&mut app, "two");
    let _task = update(&mut app, Msg::AnalyzeMission);
    let _ = update(&mut app, Msg::MissionAnalyzed(old, Ok(preview_of("old"))));
    assert!(app
        .missions
        .wizard
        .as_ref()
        .expect("wizard")
        .analysis
        .is_none());
}

#[test]
fn loading_a_saved_mission_over_typed_text_asks_first() {
    let mut app = App::new(None, String::new(), Settings::default());
    app.missions.missions.push(saved_mission());
    let _ = update(&mut app, Msg::NewMission);
    type_goal(&mut app, "my own words");
    let _ = update(&mut app, Msg::LoadSavedMission("saved-1".into()));
    assert_eq!(app.missions.goal.text().trim_end(), "my own words");
    let _ = update(&mut app, Msg::ConfirmLoadSaved);
    assert!(app
        .missions
        .goal
        .text()
        .contains("Finish the Arabic screen"));
}
