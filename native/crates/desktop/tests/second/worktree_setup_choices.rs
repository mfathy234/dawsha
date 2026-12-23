//! Settings and failure choices for a new worktree setup.

use dawsha_core::message::Message;
use dawsha_desktop::app::{update, App, Msg, SettingsSection};
use dawsha_desktop::settings::Settings;
use dawsha_desktop::worktree_setup::SetupRun;
use dawsha_workspace::create_setup_command;
use std::fs;
use std::process::Command;
use std::time::{SystemTime, UNIX_EPOCH};

fn temp_repo(label: &str) -> std::path::PathBuf {
    let stamp = SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .map_or(0, |duration| duration.as_nanos());
    let root = std::env::temp_dir().join(format!(
        "dawsha-desktop-{label}-{}-{stamp}",
        std::process::id()
    ));
    fs::create_dir_all(&root).expect("temporary repo folder should be created");
    let result = Command::new("git").arg("init").arg(&root).output();
    assert!(result.is_ok_and(|output| output.status.success()));
    root
}

#[test]
fn saves_local_file_patterns_to_the_main_checkout_and_rejects_too_many_patterns() {
    let root = temp_repo("include");
    let folder = root.to_string_lossy().into_owned();
    let mut app = App::new(None, String::new(), Settings::default());
    app.settings.folder = Some(folder.clone());
    app.setup_patterns_editor =
        iced::widget::text_editor::Content::with_text(".env\nconfig/*.json");
    app.setup_command_editor = iced::widget::text_editor::Content::with_text("npm ci");

    let _ = update(&mut app, Msg::SaveWorktreeInclude);
    let _ = update(&mut app, Msg::SaveSetupCommand);

    assert_eq!(
        fs::read_to_string(root.join(".worktreeinclude")).expect("include file should be saved"),
        ".env\nconfig/*.json"
    );
    assert_eq!(
        app.settings.worktree_setup.get(&folder).map(String::as_str),
        Some("npm ci")
    );
    let too_many = (0..1001)
        .map(|index| format!("file-{index}"))
        .collect::<Vec<_>>()
        .join("\n");
    app.setup_patterns_editor = iced::widget::text_editor::Content::with_text(&too_many);
    let _ = update(&mut app, Msg::SaveWorktreeInclude);
    assert!(app.status.contains("1,000 patterns"));
    let _ = fs::remove_dir_all(root);
}

#[test]
fn start_anyway_removes_failed_setup_and_starts_agent_with_queued_prompt() {
    let command = create_setup_command("echo setup-placeholder").expect("command parses");
    let cwd = "C:\\temp\\dawsha-failed-worktree";
    let mut app = App::new(None, String::new(), Settings::default());
    app.setup_runs.push(SetupRun {
        opening: Default::default(),
        cwd: cwd.into(),
        index: 0,
        prompt: Some("continue after setup".into()),
        command,
        seen: true,
        failed: true,
        ignored_session: None,
    });

    let _ = update(&mut app, Msg::StartAnywayWorktreeSetup(cwd.into()));

    assert!(app.setup_runs.is_empty());
    assert!(app.unsent.iter().any(
        |message| matches!(message, Message::Spawn { cwd: spawn_cwd, .. } if spawn_cwd == cwd)
    ));
    assert_eq!(
        app.pending_prompts
            .first()
            .map(|prompt| prompt.text.as_str()),
        Some("continue after setup")
    );
}

#[test]
fn saving_before_the_local_file_patterns_arrived_keeps_the_file() {
    let root = temp_repo("unread");
    fs::write(root.join(".worktreeinclude"), ".env").expect("include file should be written");
    let mut app = App::new(None, String::new(), Settings::default());
    app.settings.folder = Some(root.to_string_lossy().into_owned());
    app.show_settings = true;
    // The read is asked for but not run, so the box is still empty.
    let _read = update(
        &mut app,
        Msg::SettingsSectionChanged(SettingsSection::ProjectSetup),
    );

    let _ = update(&mut app, Msg::SaveWorktreeInclude);

    assert_eq!(
        fs::read_to_string(root.join(".worktreeinclude")).expect("include file should stay"),
        ".env"
    );
}
