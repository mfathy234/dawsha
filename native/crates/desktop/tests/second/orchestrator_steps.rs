//! The steps after a task's checks, in the window: trying a task in the app, agents that try to break the work, the
//! pictures they leave and the night's clean-ups. Temporary repositories and pretended sessions only.

use super::orchestrator::{
    a_run, act, ask, git_in, open_pane, repository, sent, temp, write, PROJECT,
};
use dawsha_core::ids::SessionId;
use dawsha_core::message::Message;
use dawsha_desktop::app::orchestrator::factory::{FactoryMsg, Of};
use dawsha_desktop::app::orchestrator::finish::Inspected;
use dawsha_desktop::app::orchestrator::git::{self, TaskPlace};
use dawsha_desktop::app::orchestrator::shots::{save, Wanted};
use dawsha_desktop::app::orchestrator::weeding::{look, Look};
use dawsha_desktop::app::orchestrator::{tick, OrchestratorMsg};
use dawsha_desktop::app::{update, App, Msg};
use dawsha_desktop::settings::Settings;
use dawsha_orchestrator::factory::{is_picture, Kept, Role, Steps, Trying};
use dawsha_orchestrator::store::{remove_shots, shot_file};
use dawsha_orchestrator::{flow, steps, Action, Run, RunState, TaskState};
use serde_json::json;
use std::path::Path;
use std::sync::mpsc;
use std::time::{Duration, Instant};

fn with_steps(run: &Run, try_it: bool, break_it: bool) -> Run {
    Run {
        steps: Steps {
            try_it,
            break_it,
            weed: false,
        },
        session: Some("1:7".into()),
        ..run.clone()
    }
}

/// A run whose one task works in pane 2, with the Orchestrator in pane 1, that tries each task in the app.
fn trying(name: &str) -> App {
    let approved = flow::approve(&a_run("r1", &["a"]), false, 2).expect("approved");
    let begun = flow::begin(&flow::claim(&approved, "a", 3), "a", "preset/a", PROJECT, 3);
    let run = with_steps(&flow::in_session(&begun, "a", "2:7"), true, false);
    let mut app = App::new(None, String::new(), Settings::default());
    app.orchestrator.open(temp(name));
    app.orchestrator.put(run.into());
    open_pane(&mut app, 1);
    open_pane(&mut app, 2);
    app.orchestrator.bind(SessionId(1), "r1", None);
    app.orchestrator.bind(SessionId(2), "r1", Some("a"));
    app
}

fn task_of(app: &App, id: &str) -> dawsha_orchestrator::Task {
    let run = app.orchestrator.run("r1").expect("the run");
    run.task(id).expect("the task").clone()
}

/// The worker says it is finished and its checks pass.
fn passes(app: &mut App) {
    let finished = json!({ "finished": true, "summary": "Done." });
    assert_eq!(ask(app, 2, "report", finished)["ok"], json!(true));
    let looked = Inspected {
        changed: vec!["a/card.rs".into()],
        checks: Vec::new(),
        rewritten: None,
    };
    let message = OrchestratorMsg::Inspected("r1".into(), "a".into(), Ok(looked));
    let _ = update(app, Msg::Orchestrator(message));
}

fn told(app: &App, session: u64, words: &str) -> bool {
    app.chat.of(SessionId(session)).is_some_and(|chat| {
        chat.compose
            .pending
            .iter()
            .any(|item| item.text.contains(words))
    })
}

#[test]
fn work_that_passed_is_tried_in_the_app_before_anyone_reviews_it() {
    let mut app = trying("tried");
    passes(&mut app);
    let held = task_of(&app, "a");
    assert_eq!(
        (held.state.clone(), held.trying),
        (TaskState::Checking, Trying::Now)
    );
    assert!(told(&app, 2, "`tried`"));
    assert!(
        !told(&app, 1, "passed its checks"),
        "not reviewed before it is tried"
    );

    // It did not work: the round fails with the agent's own note, and the next pass tries it again.
    let broken = json!({ "title": "Card", "worked": false, "note": "The stamp is missing" });
    assert_eq!(ask(&mut app, 2, "tried", broken)["ok"], json!(true));
    let held = task_of(&app, "a");
    assert_eq!((held.state.clone(), held.attempts), (TaskState::Working, 2));
    assert_eq!((held.trying, held.shots.len()), (Trying::No, 1));
    assert!(told(&app, 2, "The stamp is missing"));

    passes(&mut app);
    assert_eq!(task_of(&app, "a").trying, Trying::Now);
    // A picture is asked for when it worked.
    let no_picture = json!({ "title": "Card", "worked": true });
    assert_eq!(ask(&mut app, 2, "tried", no_picture)["ok"], json!(false));

    // The picture was read beside the window's thread and kept under a name of Dawsha's own.
    let said =
        serde_json::from_value(json!({ "title": "Card", "worked": true, "picture": "card.png" }));
    let of = Of {
        run: "r1".into(),
        task: "a".into(),
    };
    let (reply, heard) = mpsc::channel();
    let kept = FactoryMsg::Tried(
        of,
        said.expect("read"),
        Ok("abcdefghij0123456789".into()),
        reply,
    );
    let _ = update(&mut app, Msg::Orchestrator(OrchestratorMsg::Factory(kept)));
    assert!(heard.try_recv().expect("an answer").ok);
    let held = task_of(&app, "a");
    assert_eq!(
        (held.state.clone(), held.trying),
        (TaskState::Checking, Trying::Done)
    );
    assert_eq!(
        held.shots.len(),
        1,
        "the same thing tried again takes the old one's place"
    );
    assert_eq!(held.shots[0].picture, "abcdefghij0123456789");

    // Its files are looked at once more, and only then does the Orchestrator hear of it.
    let looked = Inspected {
        changed: vec!["a/card.rs".into()],
        checks: Vec::new(),
        rewritten: None,
    };
    let message = OrchestratorMsg::Inspected("r1".into(), "a".into(), Ok(looked));
    let _ = update(&mut app, Msg::Orchestrator(message));
    assert!(told(&app, 1, "passed its checks"));
}

#[test]
fn an_agent_that_shows_nothing_in_time_does_not_hold_its_task() {
    let mut app = trying("untried");
    passes(&mut app);
    assert_eq!(task_of(&app, "a").trying, Trying::Now);
    let start = Instant::now();
    for seconds in [0, 20, 17 * 60] {
        let _ = tick(&mut app, start + Duration::from_secs(seconds));
    }
    let held = task_of(&app, "a");
    assert_eq!(
        (held.state, held.trying),
        (TaskState::Checking, Trying::Skipped)
    );
    let run = app.orchestrator.run("r1").expect("the run");
    assert!(run
        .decisions
        .iter()
        .any(|d| d.text.contains("without a picture")));
}

#[test]
fn what_a_breaker_changes_is_never_committed_and_its_finding_is_fixed_inside_the_plan() {
    let root = temp("breaker");
    let repo = repository(&root);
    let project = repo.to_string_lossy().into_owned();
    let (branch, _) = git::reserve(&project, "dawsha/goal").expect("a branch");
    let place = TaskPlace {
        project: project.clone(),
        collect: root.join("collect"),
        run_branch: branch.clone(),
        task: "break-1-a".into(),
        held: None,
    };
    let (worktree, own) = git::task_worktree(&place).expect("a worktree");
    write(&worktree, "src/price.txt", "broken on purpose\n");
    write(&worktree, "hack.txt", "left behind\n");
    let tip = git_in(&repo, &["rev-parse", &branch]);

    let approved = flow::approve(&a_run("r1", &["a"]), false, 2).expect("approved");
    let run = Run {
        project: project.clone(),
        branch: branch.clone(),
        ..with_steps(&approved, false, true)
    };
    let built = flow::done(&flow::claim(&run, "a", 3), "a", 4);
    assert_eq!((built.round, built.state), (1, RunState::Working));
    let begun = flow::begin(
        &flow::claim(&built, "break-1-a", 5),
        "break-1-a",
        &own,
        &worktree,
        5,
    );
    let other = flow::stop_task(&begun, "break-1-b", 5).expect("stopped");
    let mut app = App::new(None, String::new(), Settings::default());
    app.orchestrator.open(root.join("store"));
    app.orchestrator
        .put(flow::in_session(&other, "break-1-a", "3:7").into());
    open_pane(&mut app, 3);
    app.orchestrator.bind(SessionId(3), "r1", Some("break-1-a"));

    // It reports; it cannot ask, show a task as tried, or hand in clean-ups.
    for (tool, arguments) in [
        ("ask", json!({ "question": "May I?" })),
        (
            "tried",
            json!({ "title": "T", "worked": true, "picture": "x.png" }),
        ),
        ("weed", json!({ "title": "W" })),
    ] {
        assert_eq!(
            ask(&mut app, 3, tool, arguments)["ok"],
            json!(false),
            "{tool}"
        );
    }
    let finding = json!({ "title": "Price goes wrong", "what": "It shows text", "steps": "Open it",
        "shown": true, "about": "a" });
    let listed = ask(&mut app, 3, "found", finding);
    assert_eq!(listed["result"]["finding"], json!("f1"), "{listed}");
    let finished = json!({ "finished": true, "summary": "One problem." });
    assert_eq!(ask(&mut app, 3, "report", finished)["ok"], json!(true));

    let run = app.orchestrator.run("r1").expect("the run").clone();
    let breaker = run.task("break-1-a").expect("the breaker");
    assert_eq!(
        breaker.state,
        TaskState::Done,
        "ended without checks, commit or merge"
    );
    assert!(breaker.changed.is_empty() && breaker.checks.is_empty());
    assert!(sent(
        &app,
        |m| matches!(m, Message::Kill { session } if *session == SessionId(3))
    ));
    assert_eq!(
        git_in(&repo, &["rev-parse", &branch]),
        tip,
        "the run's branch is as it was"
    );
    assert_eq!(git_in(Path::new(&worktree), &["rev-parse", "HEAD"]), tip);
    assert!(git_in(Path::new(&worktree), &["status", "--porcelain"]).contains("hack.txt"));

    let fix = run.task("fix-f1").expect("a fix");
    assert_eq!(
        (fix.role, fix.may_change.clone()),
        (Role::Fix, vec!["a".to_string()])
    );
    assert_eq!(run.progress(), (1, 1), "only the plan's tasks are counted");
    assert!(run.is_open());
}

#[test]
fn a_picture_is_kept_as_a_copy_under_dawshas_own_name_and_goes_with_the_run() {
    let root = temp("shots");
    let repo = repository(&root);
    let project = repo.to_string_lossy().into_owned();
    let picture = image::RgbaImage::from_pixel(2400, 1200, image::Rgba([10, 120, 200, 255]));
    picture.save(repo.join("card.png")).expect("a picture");
    let store = root.join("store");
    let wanted = |path: &str| Wanted {
        store: store.clone(),
        run: "r1".into(),
        project: project.clone(),
        worktree: project.clone(),
        path: path.into(),
    };

    let id = save(&wanted("card.png")).expect("kept");
    assert!(is_picture(&id));
    let file = shot_file(&store, "r1", &id).expect("a file name");
    let kept = image::open(&file).expect("a picture");
    assert_eq!((kept.width(), kept.height()), (1600, 800), "shrunk");

    // A network path is refused before any file call, and a file that is no picture is not kept.
    assert!(save(&wanted(r"\\server\share\card.png")).is_err());
    assert!(save(&wanted("src/price.txt")).is_err(), "not a picture");

    remove_shots(&store, "r1").expect("removed");
    assert!(!file.exists());
}

#[test]
fn a_clean_up_is_one_commit_that_enters_the_runs_branch_only_when_kept() {
    let root = temp("weeds");
    let repo = repository(&root);
    let project = repo.to_string_lossy().into_owned();
    let start = git_in(&repo, &["rev-parse", "HEAD"]);
    let (branch, _) = git::reserve(&project, "dawsha/goal").expect("a branch");
    let collect = root.join("collect");
    let place = TaskPlace {
        project: project.clone(),
        collect: collect.clone(),
        run_branch: branch.clone(),
        task: "weed-1".into(),
        held: None,
    };
    let (worktree, _) = git::task_worktree(&place).expect("a worktree");
    let weed = |title: &str| {
        look(&Look {
            project: project.clone(),
            worktree: worktree.clone(),
            title: title.into(),
            checks: Vec::new(),
            saved: Vec::new(),
            agreed: Vec::new(),
            refused: Vec::new(),
        })
    };
    assert!(weed("Nothing").is_err(), "nothing changed");
    write(&worktree, "src/price.txt", "2\n");
    let first = weed("Clearer price").expect("committed");
    assert!(steps::is_commit(&first.commit));
    assert_eq!(
        (first.files.clone(), first.added, first.removed),
        (vec!["src/price.txt".to_string()], 1, 1)
    );
    write(&worktree, "src/price.txt", "3\n");
    let second = weed("Simpler price").expect("committed");
    let tip = || git_in(&repo, &["rev-parse", &branch]);
    assert_eq!(
        tip(),
        start,
        "nothing is in the run's branch before the person keeps it"
    );

    // The second one builds on the first: alone it does not fit, and the branch stays exactly as it was.
    assert!(git::keep_weed(&project, &collect, &branch, &second.commit).is_err());
    assert_eq!(tip(), start);
    assert_eq!(git_in(&collect, &["status", "--porcelain"]), "");
    git::keep_weed(&project, &collect, &branch, &first.commit).expect("kept");
    assert_eq!(
        git_in(&repo, &["show", &format!("{branch}:src/price.txt")]),
        "2"
    );
    assert!(git::keep_weed(&project, &collect, &branch, "--exec=x").is_err());

    // What Dawsha puts back is as the last clean-up left it.
    write(&worktree, "src/price.txt", "9\n");
    write(&worktree, "new.txt", "x\n");
    git::put_back(&worktree, &git::uncommitted(&worktree).expect("listed")).expect("put back");
    assert_eq!(git_in(Path::new(&worktree), &["status", "--porcelain"]), "");

    // A linked folder leads out of the worktree: what is behind it stays.
    let outside = root.join("outside");
    std::fs::create_dir_all(&outside).expect("a folder");
    std::fs::write(outside.join("mine.txt"), "keep").expect("a file");
    let linked = Path::new(&worktree.replace('/', std::path::MAIN_SEPARATOR_STR)).join("linked");
    #[cfg(windows)]
    {
        let made = std::process::Command::new("cmd")
            .args(["/c", "mklink", "/J"])
            .args([&linked, &outside])
            .output()
            .expect("mklink");
        assert!(made.status.success());
    }
    #[cfg(unix)]
    std::os::unix::fs::symlink(&outside, &linked).expect("a link");
    assert!(linked.join("mine.txt").is_file(), "it leads out");
    assert!(git::put_back(&worktree, &["linked/mine.txt".to_string()]).is_err());
    assert!(outside.join("mine.txt").is_file());
    #[cfg(windows)]
    std::fs::remove_dir(&linked).expect("only the link goes");
    #[cfg(unix)]
    std::fs::remove_file(&linked).expect("only the link goes");
    assert_eq!(git_in(&repo, &["rev-parse", "HEAD"]), start);
    assert_eq!(git_in(&repo, &["status", "--porcelain"]), "");

    // On the list, also of a run that is done: dropping only marks it, and one that is in stays in.
    let done = flow::done(
        &flow::claim(
            &flow::approve(&a_run("r1", &["a"]), false, 2).expect("approved"),
            "a",
            3,
        ),
        "a",
        4,
    );
    let lines = (first.added, first.removed);
    let listed =
        steps::weeded(&done, "Clearer price", &first.files, lines, &first.commit).expect("one");
    let listed = steps::weeded(
        &listed,
        "Simpler price",
        &second.files,
        lines,
        &second.commit,
    )
    .expect("two");
    assert_eq!(listed.state, RunState::Done);
    let mut app = App::new(None, String::new(), Settings::default());
    app.orchestrator.open(root.join("store"));
    app.orchestrator.put(listed.into());
    let weed = |keep: bool, id: &str| Action::Weed {
        run: "r1".into(),
        weed: id.into(),
        keep,
    };
    act(&mut app, weed(false, "w2"));
    let kept = FactoryMsg::Kept("r1".into(), "w1".into(), Ok(()));
    let _ = update(&mut app, Msg::Orchestrator(OrchestratorMsg::Factory(kept)));
    act(&mut app, weed(false, "w1"));
    let run = app.orchestrator.run("r1").expect("the run");
    let states: Vec<Kept> = run.weeds.iter().map(|w| w.state).collect();
    assert_eq!(states, [Kept::Kept, Kept::Dropped]);
}
