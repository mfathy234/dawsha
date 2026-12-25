use dawsha_chat::todo::Progress;
use dawsha_desktop::chat_log::PlanLine;
use dawsha_desktop::check_finder::{find_checks, CheckKind};
use dawsha_desktop::frame::model::State;
use dawsha_desktop::silence::{command_running, silent_minutes};
use dawsha_desktop::todo_truth::{self, Mark};
use std::path::Path;
use std::sync::atomic::{AtomicUsize, Ordering};
use std::time::Duration;

#[test]
fn a_step_turns_only_while_its_session_works() {
    let held = [
        Some(State::Needs),
        Some(State::Done),
        Some(State::Idle),
        Some(State::Exited),
        None,
    ];
    for state in held {
        assert_eq!(
            todo_truth::mark("in_progress", state),
            Mark::Paused,
            "{state:?}"
        );
        assert_eq!(todo_truth::active_words(1, state), "1 paused");
        assert_eq!(todo_truth::mark("completed", state), Mark::Done);
        assert_eq!(todo_truth::mark("pending", state), Mark::Open);
    }
    let working = Some(State::Working);
    assert_eq!(todo_truth::mark("in_progress", working), Mark::Turning);
    assert_eq!(todo_truth::active_words(1, working), "1 in progress");

    let progress = Progress {
        done: 1,
        total: 3,
        current: "Fix the totals".into(),
    };
    let plan = [PlanLine {
        status: "in_progress".into(),
        label: "Fix the totals".into(),
        active: None,
    }];
    assert_eq!(
        todo_truth::line(&progress, Some(&plan), Some(State::Idle)),
        "To-dos 1/3 · 1 paused · Fix the totals"
    );
    assert_eq!(
        todo_truth::line(&progress, Some(&plan), working),
        "To-dos 1/3 · Fix the totals"
    );
}

fn found(files: &[(&str, &str)]) -> Vec<(CheckKind, String)> {
    static NEXT: AtomicUsize = AtomicUsize::new(0);
    let folder = std::env::temp_dir().join(format!(
        "dawsha-checks-{}-{}",
        std::process::id(),
        NEXT.fetch_add(1, Ordering::SeqCst)
    ));
    std::fs::create_dir_all(&folder).expect("folder");
    for (name, text) in files {
        std::fs::write(folder.join(name), text).expect("file");
    }
    let checks = find_checks(&folder, &[])
        .into_iter()
        .map(|check| (check.kind, check.command.display))
        .collect();
    std::fs::remove_dir_all(&folder).expect("cleared");
    checks
}

#[test]
fn each_kind_of_project_offers_its_own_checks() {
    use CheckKind::{Build, Lint, Tests};
    let owned = |list: &[(CheckKind, &str)]| -> Vec<(CheckKind, String)> {
        list.iter()
            .map(|(kind, words)| (*kind, words.to_string()))
            .collect()
    };
    assert_eq!(
        found(&[(
            "package.json",
            r#"{"scripts":{"build":"vite build","test":"vitest","lint":"eslint ."}}"#
        )]),
        owned(&[
            (Build, "npm run build"),
            (Tests, "npm test"),
            (Lint, "npm run lint")
        ])
    );
    let untested = r#"{"scripts":{"test":"echo \"Error: no test specified\" && exit 1"}}"#;
    assert_eq!(found(&[("package.json", untested)]), Vec::new());
    assert_eq!(
        found(&[("Cargo.toml", "[package]")]),
        owned(&[
            (Build, "cargo build"),
            (Tests, "cargo test"),
            (Lint, "cargo clippy")
        ])
    );
    assert_eq!(
        found(&[("Shop.sln", ""), ("Shop.csproj", "")]),
        owned(&[
            (Build, "dotnet build Shop.sln"),
            (Tests, "dotnet test Shop.sln"),
            (Lint, "dotnet format Shop.sln --verify-no-changes")
        ])
    );
    assert_eq!(
        found(&[("pyproject.toml", "[tool.ruff]\n[tool.pytest.ini_options]")]),
        owned(&[(Tests, "python -m pytest"), (Lint, "ruff check .")])
    );
    assert_eq!(
        found(&[("go.mod", "module shop")]),
        owned(&[
            (Build, "go build ./..."),
            (Tests, "go test ./..."),
            (Lint, "go vet ./...")
        ])
    );
    assert_eq!(found(&[]), Vec::new());
    assert!(find_checks(Path::new("Z:/no-such-folder"), &[]).is_empty());
}

#[test]
fn only_a_quiet_working_session_is_silent() {
    let long = Duration::from_secs(12 * 60);
    let short = Duration::from_secs(9 * 60);
    assert_eq!(
        silent_minutes(State::Working, long, Some(long), false),
        Some(12)
    );
    assert_eq!(silent_minutes(State::Working, long, None, false), Some(12));
    // The first output, or a new line in the log, takes the mark away.
    assert_eq!(
        silent_minutes(State::Working, short, Some(long), false),
        None
    );
    assert_eq!(
        silent_minutes(State::Working, long, Some(short), false),
        None
    );
    // A permission question, and a command the agent reports, are not silence.
    assert_eq!(silent_minutes(State::Needs, long, Some(long), false), None);
    assert_eq!(silent_minutes(State::Idle, long, Some(long), false), None);
    assert_eq!(silent_minutes(State::Working, long, Some(long), true), None);

    let call = r#"{"type":"assistant","message":{"content":[{"type":"tool_use","id":"t1","name":"Bash","input":{}}]}}"#;
    let answer =
        r#"{"type":"user","message":{"content":[{"type":"tool_result","tool_use_id":"t1"}]}}"#;
    assert!(command_running(call));
    assert!(!command_running(&format!("{call}\n{answer}")));
    let codex = r#"{"type":"response_item","payload":{"type":"function_call","name":"shell_command","call_id":"c1"}}"#;
    assert!(command_running(codex));
}
