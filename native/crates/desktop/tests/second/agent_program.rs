//! What an agent pane starts: always a full path outside the project, and never text `cmd.exe` would run.

use dawsha_desktop::agent_program::find;
use dawsha_desktop::missions_ui::locator::Search;
use dawsha_desktop::pane::Kind;
use std::fs;
use std::path::PathBuf;

fn folder(name: &str) -> PathBuf {
    let root = std::env::temp_dir().join(format!("dawsha-program-{name}-{}", std::process::id()));
    let _ = fs::remove_dir_all(&root);
    fs::create_dir_all(&root).expect("a temp folder");
    root
}

fn search(path: &[&PathBuf]) -> Search {
    Search {
        windows: true,
        path_dirs: path.iter().map(|dir| dir.to_path_buf()).collect(),
        ..Search::default()
    }
}

#[test]
fn a_bare_name_is_never_started() {
    let empty = folder("none");
    let refused = find(Kind::Claude, None, &[], &search(&[&empty]));
    assert!(refused.is_err(), "{refused:?}");
}

#[test]
fn the_native_program_runs_by_itself_and_a_script_by_its_full_path() {
    let tools = folder("tools and more");
    let script = tools.join("codex.cmd");
    fs::write(&script, "script").expect("a script");
    let shim = find(Kind::Codex, None, &["resume".into()], &search(&[&tools])).expect("found");
    assert_eq!(shim.program, "cmd.exe");
    let full = script.to_string_lossy().into_owned();
    assert_eq!(shim.before, ["/d", "/c", "call", full.as_str()]);

    let program = tools.join("codex.exe");
    fs::write(&program, "program").expect("a program");
    let native = find(Kind::Codex, None, &["a & b".into()], &search(&[&tools])).expect("found");
    assert_eq!(PathBuf::from(native.program), program);
    assert!(native.before.is_empty());
}

#[test]
fn a_script_gets_nothing_that_would_start_another_command() {
    let tools = folder("shell");
    fs::write(tools.join("codex.cmd"), "script").expect("a script");
    for word in ["x & calc", "%PATH%", "a > b", "a\"b"] {
        let found = find(Kind::Codex, None, &[word.into()], &search(&[&tools]));
        assert!(found.is_err(), "{word}: {found:?}");
    }
}
