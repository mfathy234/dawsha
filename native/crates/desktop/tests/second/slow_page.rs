use dawsha_desktop::app::slow::SlowMsg;
use dawsha_desktop::app::{self, App, Layout, Msg};
use dawsha_desktop::settings::Settings;
use dawsha_desktop::slow::hook_edit::{apply, defined_in, undo, Change};
use dawsha_desktop::slow::report::Period;
use std::fs;
use std::path::PathBuf;

fn folder(name: &str) -> PathBuf {
    let dir = std::env::temp_dir().join(format!("dawsha-slow-{name}-{}", std::process::id()));
    let _ = fs::remove_dir_all(&dir);
    fs::create_dir_all(dir.join(".claude")).unwrap();
    dir
}

const SETTINGS: &str = "{\n\t\"model\": \"opus\",\r\n  \"hooks\": {\"PostToolUse\": [{\"matcher\": \"Edit\", \"hooks\": [{\"type\": \"command\", \"command\": \"node format.js\"}]}]}}";

#[test]
fn a_hook_is_moved_or_removed_and_undo_puts_the_file_back_byte_for_byte() {
    let project = folder("hook");
    let file = project.join(".claude/settings.json");
    fs::write(&file, SETTINGS).unwrap();
    let backups = project.join("backups");
    assert_eq!(
        defined_in(&project, "PostToolUse", "node format.js"),
        [".claude/settings.json"]
    );
    for change in [
        Change::AtEnd {
            command: "node format.js".into(),
        },
        Change::TurnOff {
            event: "PostToolUse".into(),
            command: "node format.js".into(),
        },
    ] {
        let changes = apply(&project, &change, &backups).unwrap();
        let now: serde_json::Value = serde_json::from_slice(&fs::read(&file).unwrap()).unwrap();
        assert!(now["hooks"].get("PostToolUse").is_none());
        let moved = matches!(change, Change::AtEnd { .. });
        assert_eq!(now["hooks"].get("Stop").is_some(), moved);
        assert_eq!(now["model"], "opus");
        undo(&changes).unwrap();
        assert_eq!(fs::read(&file).unwrap(), SETTINGS.as_bytes());
    }
    let changes = apply(
        &project,
        &Change::AtEnd {
            command: "node format.js".into(),
        },
        &backups,
    )
    .unwrap();
    fs::write(&file, "{}").unwrap();
    assert!(undo(&changes).is_err(), "a later edit is not thrown away");
    assert_eq!(fs::read(&file).unwrap(), b"{}");
    fs::remove_dir_all(&project).unwrap();
}

#[test]
fn the_processor_is_looked_at_only_while_the_page_is_open() {
    let mut app = App::new(None, String::new(), Settings::default());
    app.settings_file = None;
    let _ = app::update(&mut app, Msg::SetLayout(Layout::Grid));
    let _ = app::update(&mut app, Msg::Tick);
    assert!(!app.slow.watching());
    let _ = app::update(&mut app, Msg::SetLayout(Layout::Slow));
    let _ = app::update(&mut app, Msg::Slow(SlowMsg::Period(Period::Now)));
    let _ = app::update(&mut app, Msg::Tick);
    assert!(app.slow.watching());
    let _ = app::update(&mut app, Msg::Slow(SlowMsg::Looked(None)));
    let _ = app::update(&mut app, Msg::SetLayout(Layout::Grid));
    let _ = app::update(&mut app, Msg::Tick);
    assert!(!app.slow.watching());
}

#[cfg(target_os = "macos")]
#[test]
fn a_busy_program_of_a_session_is_listed_and_stopped() {
    use dawsha_core::ids::SessionId;
    use dawsha_desktop::slow::cpu::{look, stop, uses, Root, Use};
    use std::time::Duration;
    let mut shell = std::process::Command::new("/bin/sh")
        .args(["-c", "/usr/bin/perl -e '1 while 1'; :"])
        .spawn()
        .expect("start a session's shell");
    let roots = [Root {
        session: SessionId(7),
        pid: shell.id(),
        shell: true,
    }];
    let me = std::process::id();
    std::thread::sleep(Duration::from_millis(300));
    let before = look(&roots, me).expect("a look");
    std::thread::sleep(Duration::from_secs(1));
    let now = look(&roots, me).expect("a second look");
    let listed = uses(&before, &now, &roots, me, 1);
    let program = listed.iter().find_map(|one| match one {
        Use::Program { process, name, .. } => Some((*process, name.clone())),
        _ => None,
    });
    let stopped = program.as_ref().map(|(process, _)| {
        let mut other = *process;
        other.created -= 10_000_000;
        (stop(shell.id(), other), stop(shell.id(), *process))
    });
    if !matches!(stopped, Some((_, Ok(())))) {
        let _ = dawsha_winsafe::end_tree(shell.id());
    }
    let _ = shell.wait();
    let (_, name) = program.unwrap_or_else(|| panic!("not listed: {listed:?}"));
    assert!(name.starts_with("perl"), "{name}");
    let (other, same) = stopped.expect("it was stopped");
    assert!(other.is_err() && same.is_ok());
}
