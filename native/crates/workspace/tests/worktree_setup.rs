//! Setup commands for a new worktree and the registry of worktrees waiting for their setup.

mod common;

use common::temp_folder;
use dawsha_workspace::{
    create_setup_command, sanitize_pending_worktrees, PendingSetupLaunch, PendingWorktreeSetup,
    PendingWorktrees,
};
use std::fs;
use std::process::Command;
use std::sync::{Arc, Mutex};

fn run(command: &dawsha_workspace::SetupCommand, cwd: &std::path::Path) -> bool {
    Command::new(&command.file)
        .args(&command.args)
        .current_dir(cwd)
        .status()
        .map(|status| status.success())
        .unwrap_or(false)
}

#[cfg(windows)]
#[test]
fn stops_after_a_failed_command_instead_of_hiding_it_behind_the_next_stack() {
    let cwd = temp_folder("setup-fail");
    let setup = create_setup_command("cmd /c exit 7\necho should-not-run > hidden-failure.txt")
        .expect("setup");
    assert!(!run(&setup, &cwd));
    assert!(!cwd.join("hidden-failure.txt").exists());
}

#[cfg(windows)]
#[test]
fn runs_multiline_setup_in_its_own_folder_and_removes_its_temporary_script() {
    let cwd = temp_folder("setup-multi");
    let setup =
        create_setup_command("echo first > ready.txt\necho second >> ready.txt").expect("setup");
    assert!(run(&setup, &cwd));
    assert!(fs::read_to_string(cwd.join("ready.txt"))
        .expect("ready")
        .contains("second"));
    let script = setup.script().expect("script path").to_string();
    assert!(std::path::Path::new(&script).exists());
    drop(setup);
    assert!(!std::path::Path::new(&script).exists());
}

#[cfg(windows)]
#[test]
fn starts_each_stack_command_in_the_worktree_root() {
    let cwd = temp_folder("setup-root");
    fs::create_dir_all(cwd.join("api")).expect("api");
    fs::create_dir_all(cwd.join("web")).expect("web");
    let setup = create_setup_command(
        "cd \"api\" && echo restored > ready.txt\ncd \"web\" && echo installed > ready.txt",
    )
    .expect("setup");
    assert!(run(&setup, &cwd));
    assert!(fs::read_to_string(cwd.join("api").join("ready.txt"))
        .expect("api")
        .contains("restored"));
    assert!(fs::read_to_string(cwd.join("web").join("ready.txt"))
        .expect("web")
        .contains("installed"));
}

#[test]
fn rejects_malformed_paths_and_bounds_the_persisted_registry() {
    let launch = PendingSetupLaunch {
        agent: "codex".to_string(),
        prompt: Some("hello".to_string()),
        initial_input: None,
        command: None,
        full_access: Some(true),
    };
    let valid = PendingWorktreeSetup {
        path: "C:\\work\\tree".to_string(),
        repo: "C:\\work\\repo".to_string(),
        launch: Some(launch.clone()),
    };
    let bad_path = PendingWorktreeSetup {
        path: "../outside".to_string(),
        repo: valid.repo.clone(),
        launch: None,
    };
    let bad_repo = PendingWorktreeSetup {
        path: valid.path.clone(),
        repo: "bad\0root".to_string(),
        launch: None,
    };
    let kept = sanitize_pending_worktrees(vec![valid.clone(), bad_path, bad_repo, valid.clone()]);
    assert_eq!(kept, vec![valid]);
    let many: Vec<PendingWorktreeSetup> = (0..600)
        .map(|index| PendingWorktreeSetup {
            path: format!("/work/tree{index}"),
            repo: "/work/repo".to_string(),
            launch: None,
        })
        .collect();
    assert_eq!(sanitize_pending_worktrees(many).len(), 500);
}

#[test]
fn drops_a_launch_for_an_unknown_agent() {
    let entry = PendingWorktreeSetup {
        path: "/work/tree".to_string(),
        repo: "/work/repo".to_string(),
        launch: Some(PendingSetupLaunch {
            agent: "unknown".to_string(),
            prompt: None,
            initial_input: None,
            command: None,
            full_access: None,
        }),
    };
    let kept = sanitize_pending_worktrees(vec![entry]);
    assert_eq!(kept.len(), 1);
    assert!(kept[0].launch.is_none());
}

#[test]
fn claims_a_checkout_only_once_persists_its_prompt_and_requires_setup_after_restart() {
    let folder = temp_folder("pending-claim");
    let folder_text = folder.to_string_lossy().into_owned();
    let saved = Arc::new(Mutex::new(Vec::<PendingWorktreeSetup>::new()));
    let writer = saved.clone();
    let mut registry = PendingWorktrees::new(
        Vec::new(),
        Box::new(move |entries| {
            *writer.lock().expect("lock") = entries.to_vec();
        }),
    );
    registry.register(&folder_text, &folder_text);
    let canonical = dawsha_git::real_path(&folder)
        .expect("real folder")
        .to_string_lossy()
        .into_owned();
    assert_eq!(
        registry.claim(&canonical).map(|entry| entry.repo),
        Some(folder_text.clone())
    );
    assert!(registry.claim(&folder_text).is_none());
    registry.remember_launch(
        &folder_text,
        PendingSetupLaunch {
            agent: "codex".to_string(),
            prompt: Some("Keep this first prompt".to_string()),
            initial_input: None,
            command: None,
            full_access: None,
        },
    );
    let restored = saved.lock().expect("lock").clone();
    let mut reloaded = PendingWorktrees::new(restored, Box::new(|_| {}));
    assert_eq!(
        reloaded
            .claim(&folder_text)
            .and_then(|entry| entry.launch)
            .and_then(|launch| launch.prompt),
        Some("Keep this first prompt".to_string())
    );
    reloaded.complete(&folder_text);
    assert!(!reloaded.has(&folder_text));
    assert!(reloaded.claim(&folder_text).is_none());
}
