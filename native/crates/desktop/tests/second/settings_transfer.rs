//! Settings backup/import files remain inside isolated temporary folders.

use dawsha_desktop::settings::{save_setup_command, Settings, Theme};
use dawsha_desktop::settings_transfer::{apply_import, export_to, read_import};
use dawsha_services::run_commands::{RunCustomCommand, RunOverride};
use std::fs;
use std::path::PathBuf;
use std::sync::atomic::{AtomicUsize, Ordering};

/// A folder of its own for each test: they run at the same time, and one must not empty another's.
fn temp_folder() -> PathBuf {
    static NEXT: AtomicUsize = AtomicUsize::new(0);
    let folder = std::env::temp_dir().join(format!(
        "dawsha-settings-transfer-test-{}-{}",
        std::process::id(),
        NEXT.fetch_add(1, Ordering::Relaxed)
    ));
    let _ = fs::remove_dir_all(&folder);
    fs::create_dir_all(&folder).expect("temporary folder is created");
    folder
}

#[test]
fn exported_settings_are_previewed_and_round_trip() {
    let folder = temp_folder();
    let path = folder.join("settings.json");
    let expected = Settings {
        theme: Theme::Midnight,
        notification_sound: true,
        ..Settings::default()
    };

    export_to(&path, &expected).expect("export writes to the chosen temporary folder");
    let preview = read_import(&path, &Settings::default()).expect("export validates");
    assert_eq!(preview.settings, expected);
    assert!(preview.changed.contains(&"theme".into()));
    assert!(preview.changed.contains(&"notificationSound".into()));
}

#[test]
fn exports_leave_machine_paths_and_session_numbers_out() {
    let folder = temp_folder();
    let path = folder.join("local-settings.json");
    let settings = Settings {
        folder: Some(r"C:\work\private".into()),
        recent_folders: vec![r"C:\work\private".into()],
        mini_bounds: Some(dawsha_desktop::settings::MiniBounds {
            x: 10.0,
            y: 20.0,
            width: 300.0,
            height: 200.0,
        }),
        ..Settings::default()
    };
    export_to(&path, &settings).expect("export writes to the chosen temporary folder");
    let value: serde_json::Value =
        serde_json::from_slice(&fs::read(&path).expect("temporary export is readable"))
            .expect("temporary export is JSON");
    let data = value.get("data").and_then(serde_json::Value::as_object);
    assert!(data.is_some_and(|data| {
        ["folder", "recentFolders", "miniBounds", "miniHidden"]
            .iter()
            .all(|key| !data.contains_key(*key))
    }));
}

#[test]
fn missing_keys_keep_current_settings_when_the_preview_is_applied() {
    let folder = temp_folder();
    let path = folder.join("partial.json");
    fs::write(
        &path,
        r#"{"app":"dawsha","kind":"settings-export","version":1,"data":{"theme":"nord"}}"#,
    )
    .expect("partial export is written to a temporary folder");
    let current = Settings {
        notification_sound: true,
        folder: Some(r"C:\work\current".into()),
        ..Settings::default()
    };
    let preview = read_import(&path, &current).expect("partial export validates");
    let applied = apply_import(&current, &preview).expect("import applies over current settings");
    // That theme is gone; its file still opens, as the closest one.
    assert_eq!(applied.theme, Theme::SlatePaper);
    assert!(applied.notification_sound);
    assert_eq!(applied.folder, current.folder);
}

#[test]
fn commands_that_start_programs_never_leave_or_enter_with_a_settings_file() {
    let folder = temp_folder();
    let path = folder.join("commands.json");
    let mut settings = Settings {
        run_commands: vec![RunOverride {
            project_id: "local-project".into(),
            folder: r"C:\work\مشروع".into(),
            commands: vec![RunCustomCommand {
                id: "lint".into(),
                name: "Lint".into(),
                cwd: ".".into(),
                shell_command: "npm run lint".into(),
            }],
        }],
        ..Settings::default()
    };
    save_setup_command(&mut settings, r"C:\work\مشروع", "cargo test")
        .expect("worktree setup is valid");
    export_to(&path, &settings).expect("export writes to the chosen temporary folder");
    let text = fs::read_to_string(&path).expect("temporary export is readable");
    assert!(!text.contains("npm run lint") && !text.contains("cargo test"));
}

#[test]
fn a_network_or_relative_project_folder_is_never_listed() {
    let folder = temp_folder();
    let path = folder.join("projects.json");
    fs::write(
        &path,
        r#"{"app":"dawsha","kind":"settings-export","version":1,"data":{"projects":[{"id":"a","name":"Share","folder":"\\\\server\\share"},{"id":"b","name":"Here","folder":"relative\\place"}]}}"#,
    )
    .expect("written");
    let preview = read_import(&path, &Settings::default()).expect("valid");
    let merged = apply_import(&Settings::default(), &preview).expect("applies");
    let listed = dawsha_desktop::settings::to_json(&merged);
    assert!(!listed.contains("server") && !listed.contains("relative"));
}

#[test]
fn replace_names_the_projects_it_removes_before_it_saves() {
    let folder = temp_folder();
    let path = folder.join("replace.json");
    fs::write(
        &path,
        r#"{"app":"dawsha","kind":"settings-export","version":1,"data":{"projects":[]}}"#,
    )
    .expect("written");
    let current = dawsha_desktop::settings::parse(
        r#"{"projects":[{"id":"a","name":"Ledger","folder":"C:\\work\\ledger"}]}"#,
    )
    .0;
    let preview = read_import(&path, &current).expect("valid");
    let replacing = preview.replacing.expect("the file has a project list");
    assert!(!replacing.chosen && !replacing.asking);
    assert!(
        replacing.warning.contains("Ledger"),
        "{}",
        replacing.warning
    );
}

#[test]
fn agent_status_travels_with_an_export_but_never_turns_control_on() {
    let folder = temp_folder();
    let path = folder.join("agents.json");
    let mut theirs = Settings::default();
    theirs.agent_status.control = true;
    theirs.agent_status.codex = false;
    theirs.agent_status.ask_prompt = false;
    export_to(&path, &theirs).expect("export");

    let preview = read_import(&path, &Settings::default()).expect("valid");
    let merged = apply_import(&Settings::default(), &preview).expect("applies");
    assert!(
        !merged.agent_status.control,
        "an import never turns control on"
    );
    assert!(!merged.agent_status.codex);
    assert!(
        merged.agent_status.ask_prompt,
        "an import never stops the prompt question"
    );
    assert!(
        preview.lines.iter().any(|l| l.contains("stays off")),
        "{:?}",
        preview.lines
    );

    let mut on = Settings::default();
    on.agent_status.control = true;
    let preview = read_import(&path, &on).expect("valid");
    assert!(
        apply_import(&on, &preview)
            .expect("applies")
            .agent_status
            .control
    );
}

#[test]
fn window_picture_setting_never_turns_on_from_an_import() {
    let folder = temp_folder();
    let path = folder.join("snap-window.json");
    fs::write(&path, r#"{"app":"dawsha","kind":"settings-export","version":1,"data":{"snapWindow":true,"snapWindowKey":"Ctrl+Alt+S"}}"#)
        .expect("written");
    let preview = read_import(&path, &Settings::default()).expect("valid");
    let merged = apply_import(&Settings::default(), &preview).expect("applies");
    assert!(!merged.snap_window);
    assert!(preview
        .left_out
        .iter()
        .any(|item| item == "window pictures"));
}

#[test]
fn an_import_with_agent_switches_that_are_not_booleans_is_refused() {
    let folder = temp_folder();
    let path = folder.join("bad-agents.json");
    fs::write(
        &path,
        r#"{"app":"dawsha","kind":"settings-export","version":1,"data":{"agentStatus":{"agentControlCodex":"no"}}}"#,
    )
    .expect("written");
    assert!(read_import(&path, &Settings::default()).is_err());
}

#[test]
fn phone_permissions_never_leave_or_enter_with_a_settings_file() {
    let folder = temp_folder();
    let path = folder.join("remote-settings.json");
    let mut settings = Settings::default();
    settings.remote.capabilities.commands = true;
    settings.remote.capabilities.sessions = true;
    settings.remote.approvals_allow_config_edits = true;
    export_to(&path, &settings).expect("export writes to the chosen temporary folder");
    let text = fs::read_to_string(&path).expect("temporary export is readable");
    assert!(!text.contains("remoteAccess"));

    let mut envelope: serde_json::Value =
        serde_json::from_str(&text).expect("temporary export is JSON");
    envelope["data"]["remoteAccess"] = serde_json::json!({
        "capabilities": {"commands": true, "sessions": true},
        "approvalsAllowConfigEdits": true
    });
    fs::write(&path, envelope.to_string()).expect("temporary file is rewritten");
    let preview = read_import(&path, &Settings::default()).expect("the rest imports");
    let merged = apply_import(&Settings::default(), &preview).expect("applies");
    assert_eq!(merged.remote, Settings::default().remote);
}
