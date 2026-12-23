use dawsha_core::message::Message;
use dawsha_desktop::app::{update, App, Msg};
use dawsha_desktop::settings::Settings;
use dawsha_desktop::worktree_setup::SetupRun;
use dawsha_workspace::create_setup_command;

#[test]
fn retrying_a_failed_setup_sends_a_new_spawn_message_for_its_worktree() {
    let command =
        create_setup_command("echo retry-test").expect("the harmless test command is valid");
    let expected_file = command.file.clone();
    let expected_args = command.args.clone();
    let mut app = App::new(None, String::new(), Settings::default());
    app.setup_runs.push(SetupRun {
        opening: Default::default(),
        cwd: "C:\\temp\\dawsha-test-worktree".into(),
        index: 0,
        prompt: None,
        command,
        seen: true,
        failed: true,
        ignored_session: None,
    });

    let _ = update(
        &mut app,
        Msg::RetryWorktreeSetup("C:\\temp\\dawsha-test-worktree".into()),
    );

    assert!(app.unsent.iter().any(|message| matches!(message,
        Message::Spawn { program, args, cwd, .. }
            if *program == expected_file
                && *args == expected_args
                && *cwd == "C:\\temp\\dawsha-test-worktree"
    )));
    assert!(app.setup_runs.iter().any(|run| !run.failed && !run.seen));
}
