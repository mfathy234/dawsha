//! The Orchestrator's screens: every state draws, every press asks for the right thing, and stopping asks first.

use dawsha_desktop::app::{update, App, Msg};
use dawsha_desktop::orch::{example, phone, pull_request, Confirm, OrchUiMsg, Screen};
use dawsha_desktop::settings::Settings;
use dawsha_orchestrator::{Action, Agent, TaskState};
use iced::widget::text_editor;
use iced::{window, Size};
use std::sync::Arc;

const SIZES: [Size; 2] = [Size::new(1440.0, 900.0), Size::new(1024.0, 728.0)];

/// An empty project folder of this test process.
fn project_folder(name: &str) -> std::path::PathBuf {
    let folder = std::env::temp_dir().join(format!("dawsha-orch-{name}-{}", std::process::id()));
    std::fs::create_dir_all(&folder).expect("temporary project");
    folder
}

fn app_in(folder: &std::path::Path) -> App {
    let settings = Settings {
        folder: Some(folder.to_string_lossy().into_owned()),
        ..Settings::default()
    };
    App::new(None, String::new(), settings)
}

fn draws(app: &mut App) {
    for size in SIZES {
        app.window = size;
        let _view = dawsha_desktop::view::view(app, window::Id::unique());
    }
}

#[test]
fn every_run_and_task_state_draws_at_normal_and_narrow_widths() {
    let folder = project_folder("screens");
    let extra = ["stop", "end", "setup", "sessions"];
    for kind in example::KINDS.iter().copied().chain(extra) {
        let mut app = app_in(&folder);
        let _ = update(&mut app, Msg::OrchUi(OrchUiMsg::Example(kind.to_owned())));
        draws(&mut app);
    }

    let states = [
        TaskState::Waiting,
        TaskState::NeedsAnswer {
            question: "gone".into(),
        },
        TaskState::Working,
        TaskState::Checking,
        TaskState::Limited { until: None },
        TaskState::Failed,
        TaskState::Stopped,
        TaskState::Done,
    ];
    let mut app = app_in(&folder);
    let _ = update(&mut app, Msg::OrchUi(OrchUiMsg::Example("main".into())));
    let mut run = (*app.orch.example[0]).clone();
    run.goal = "long words ".repeat(200);
    for state in states {
        run.tasks[0].state = state;
        run.tasks[0].title = "a very long task name ".repeat(20);
        app.orch.example = vec![Arc::new(run.clone())];
        app.orch.task = None;
        draws(&mut app);
        app.orch.task = Some((run.id.clone(), run.tasks[0].id.clone()));
        draws(&mut app);
    }
}

#[test]
fn stopping_ending_and_removing_ask_before_they_act() {
    let asks = [
        (
            Confirm::StopTask {
                run: "r".into(),
                task: "t".into(),
            },
            Action::StopTask {
                run: "r".into(),
                task: "t".into(),
            },
        ),
        (
            Confirm::End { run: "r".into() },
            Action::Stop { run: "r".into() },
        ),
        (
            Confirm::RemoveRule {
                project: "p".into(),
                text: "Test it.".into(),
            },
            Action::RemoveRule {
                project: "p".into(),
                text: "Test it.".into(),
            },
        ),
        (
            Confirm::Dismiss { run: "r".into() },
            Action::Dismiss { run: "r".into() },
        ),
    ];
    for (ask, action) in asks {
        let mut screen = Screen::default();
        assert!(screen.apply(OrchUiMsg::Ask(ask.clone())).is_empty());
        assert!(screen.apply(OrchUiMsg::Cancel).is_empty());
        assert!(screen.apply(OrchUiMsg::Confirmed).is_empty());
        assert!(screen.apply(OrchUiMsg::Ask(ask)).is_empty());
        assert_eq!(screen.apply(OrchUiMsg::Confirmed), vec![action]);
    }
}

#[test]
fn each_press_asks_for_the_right_thing() {
    let mut screen = Screen::default();
    let run = || "r".to_owned();
    let answer = |remember| Action::Answer {
        run: run(),
        question: "q".into(),
        answer: "Shop database".into(),
        allowed: None,
        remember,
    };
    let press = OrchUiMsg::Answer {
        run: run(),
        question: "q".into(),
        answer: "Shop database".into(),
        allowed: None,
    };
    assert_eq!(screen.apply(press.clone()), vec![answer(true)]);
    assert!(screen.apply(OrchUiMsg::Remember(false)).is_empty());
    assert_eq!(screen.apply(press), vec![answer(false)]);

    assert!(screen.apply(OrchUiMsg::Write).is_empty());
    let send_own = OrchUiMsg::SendOwn {
        run: run(),
        question: "q".into(),
    };
    assert!(screen.apply(send_own.clone()).is_empty());
    assert!(screen
        .apply(OrchUiMsg::OwnText(" Shop database ".into()))
        .is_empty());
    assert_eq!(screen.apply(send_own), vec![answer(false)]);

    assert_eq!(
        screen.apply(OrchUiMsg::Approve(run(), 7)),
        vec![Action::Approve {
            run: run(),
            revision: 7
        }]
    );
    assert_eq!(
        screen.apply(OrchUiMsg::Pause(run())),
        vec![Action::Pause { run: run() }]
    );
    assert_eq!(
        screen.apply(OrchUiMsg::Resume(run())),
        vec![Action::Resume { run: run() }]
    );
    let retry = Action::Retry {
        run: run(),
        task: "t".into(),
    };
    assert_eq!(
        screen.apply(OrchUiMsg::Retry {
            run: run(),
            task: "t".into()
        }),
        vec![retry.clone()]
    );
    let agent = Agent {
        kind: "codex".into(),
        model: None,
    };
    let set = Action::SetAgent {
        run: run(),
        task: "t".into(),
        agent: agent.clone(),
    };
    assert_eq!(
        screen.apply(OrchUiMsg::SetAgent {
            run: run(),
            task: "t".into(),
            agent: agent.clone()
        }),
        vec![set.clone()]
    );
    assert_eq!(
        screen.apply(OrchUiMsg::GiveTo {
            run: run(),
            task: "t".into(),
            agent
        }),
        vec![set, retry]
    );
    assert!(screen.apply(OrchUiMsg::Draft("  ".into())).is_empty());
    assert!(screen.apply(OrchUiMsg::Send(run())).is_empty());
    assert!(screen
        .apply(OrchUiMsg::Draft(" Use SQL ".into()))
        .is_empty());
    assert_eq!(
        screen.apply(OrchUiMsg::Send(run())),
        vec![Action::Tell {
            run: run(),
            text: "Use SQL".into()
        }]
    );
    assert!(screen.apply(OrchUiMsg::AddRule).is_empty());
    assert!(screen
        .apply(OrchUiMsg::RuleText("Test it.".into()))
        .is_empty());
    assert_eq!(
        screen.apply(OrchUiMsg::SaveRule("p".into())),
        vec![Action::AddRule {
            project: "p".into(),
            text: "Test it.".into()
        }]
    );
}

#[test]
fn start_waits_for_a_git_folder_and_a_goal() {
    let folder = project_folder("start");
    let project = folder.to_string_lossy().into_owned();
    let mut app = app_in(&folder);
    let _ = update(&mut app, Msg::OrchUi(OrchUiMsg::SetupOpen(project.clone())));
    assert!(app.orch.apply(OrchUiMsg::SetupStart).is_empty());
    let refused = OrchUiMsg::SetupProbed(project.clone(), Err("Not git.".into()), Vec::new());
    app.orch.apply(refused);
    let goal = text_editor::Action::Edit(text_editor::Edit::Paste(Arc::new("Ship it".into())));
    app.orch.apply(OrchUiMsg::SetupGoal(goal));
    assert!(app.orch.apply(OrchUiMsg::SetupStart).is_empty());
    let checks = vec![("Tests".to_owned(), true), ("Lint".to_owned(), false)];
    app.orch
        .apply(OrchUiMsg::SetupProbed(project, Ok(()), checks));
    if let Some(form) = &mut app.orch.setup {
        form.has_agent = true;
    }
    let actions = app.orch.apply(OrchUiMsg::SetupStart);
    let [Action::Start(setup)] = actions.as_slice() else {
        panic!("expected one start, got {actions:?}");
    };
    assert_eq!(setup.goal, "Ship it");
    assert_eq!(setup.checks, vec!["Tests".to_owned()]);
    assert!(app.orch.setup.is_none());
}

#[test]
fn a_phone_row_carries_the_question_that_waits() {
    let run = example::run("main", "C:/work/shop", 10_000_000).expect("example");
    let row = phone::row(&run);
    assert_eq!(row["badge"]["word"], "Asks you");
    assert_eq!(row["can"], "pause");
    assert!(row["question"]["id"].is_string());
    assert!(row["now"].as_array().is_some_and(|tasks| !tasks.is_empty()));
}

#[test]
fn a_pull_request_waits_for_the_persons_yes() {
    let mut screen = Screen::default();
    let ask = Confirm::PullRequest { run: "r".into() };
    screen.apply(OrchUiMsg::Ask(ask));
    assert!(screen.prs.is_empty());
    screen.apply(OrchUiMsg::Cancel);
    assert!(screen.apply(OrchUiMsg::Confirmed).is_empty());
    assert!(screen.prs.is_empty());

    let listing = "worktree C:/shop\nHEAD abc\nbranch refs/heads/main\n\nworktree C:/merge\nHEAD def\nbranch refs/heads/dawsha/card\n";
    assert_eq!(
        pull_request::worktree_of(listing, "dawsha/card").as_deref(),
        Some("C:/merge")
    );
    assert_eq!(pull_request::worktree_of(listing, "dawsha"), None);
}

#[test]
fn attached_files_go_with_the_message() {
    let mut screen = Screen::default();
    screen.apply(OrchUiMsg::Attached(Ok(Some("C:/shop/notes.md".into()))));
    let sent = screen.apply(OrchUiMsg::Send("r".into()));
    assert_eq!(
        sent,
        vec![Action::Tell {
            run: "r".into(),
            text: "Attached files:\n- C:/shop/notes.md".into()
        }]
    );
    assert!(screen.files.is_empty());
}
