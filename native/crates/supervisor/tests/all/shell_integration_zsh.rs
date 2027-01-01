//! Runs a real login zsh, the default shell of macOS, in a private test PTY: the integration, typing, a new size,
//! text outside ASCII and the end of everything the shell started.

#![cfg(target_os = "macos")]

use crate::common::{pump_until, running, spawn, Screens, Supervisor};
use dawsha_core::ids::SessionId;
use dawsha_supervisor::session::{Session, SpawnSpec};
use dawsha_terminal::osc::OscEvent;
use std::time::{Duration, Instant};

fn zsh() -> Session {
    Session::spawn(
        SessionId(702),
        &SpawnSpec {
            program: "/bin/zsh".into(),
            args: vec!["-l".into()],
            cwd: Some(std::env::temp_dir()),
            // The window gives this to the supervisor (`mac_env`), and every session inherits it.
            env: vec![("LANG".into(), "en_US.UTF-8".into())],
            cols: 200,
            rows: 30,
        },
    )
    .expect("start test zsh")
}

fn until<T>(what: &str, mut found: impl FnMut() -> Option<T>) -> T {
    let end = Instant::now() + Duration::from_secs(20);
    loop {
        if let Some(value) = found() {
            return value;
        }
        assert!(Instant::now() < end, "{what}");
        std::thread::sleep(Duration::from_millis(20));
    }
}

/// Types `command` and returns the exit code and the folder the shell reports for it.
fn completion(session: &mut Session, command: &str) -> (i32, String) {
    session
        .write_input(format!("{command}\r").as_bytes())
        .expect("type harmless command");
    until("zsh did not report the command completion", || {
        session.pump();
        session
            .take_osc_events()
            .into_iter()
            .find_map(|event| match event {
                OscEvent::CommandFinished {
                    exit_code,
                    folder,
                    command: reported,
                    ..
                } if reported == command => Some((exit_code, folder)),
                _ => None,
            })
    })
}

fn shows(session: &Session, line: &str) -> bool {
    session.lines().iter().any(|l| l.trim_end() == line)
}

#[test]
fn a_login_zsh_reports_commands_and_keeps_text_size_and_history() {
    let mut session = zsh();
    let (code, folder) = completion(&mut session, "[[ -o login && -o interactive ]]");
    assert_eq!(code, 0, "a login shell that takes input");
    assert_eq!(
        std::fs::canonicalize(folder).expect("reported folder"),
        std::fs::canonicalize(std::env::temp_dir()).expect("temporary folder")
    );
    assert_eq!(completion(&mut session, "(exit 7)").0, 7);

    completion(&mut session, "echo 'مرحبا بالعالم'");
    assert!(
        shows(&session, "مرحبا بالعالم"),
        "Arabic output: {:?}",
        session.lines()
    );

    session.resize(120, 40).expect("resize");
    until("the screen did not take the size", || {
        session.pump();
        session.take_resized()
    });
    completion(&mut session, "stty size");
    assert!(
        shows(&session, "40 120"),
        "the program sees the new size: {:?}",
        session.lines()
    );

    // The system's /etc/zshrc puts the history beside the startup files, and Dawsha's are removed with the session.
    let home = std::env::var_os("ZDOTDIR")
        .or_else(|| std::env::var_os("HOME"))
        .map(std::path::PathBuf::from)
        .expect("home folder");
    std::fs::create_dir_all(&home).expect("make test home");
    let kept = format!("echo dawsha-history-{}", std::process::id());
    completion(&mut session, &kept);
    session.write_input(b"exit\r").expect("type exit");
    until("zsh did not exit", || {
        session.pump();
        session.exit_code()
    });
    drop(session);
    let history = std::fs::read(home.join(".zsh_history")).unwrap_or_default();
    assert!(
        String::from_utf8_lossy(&history).contains(&kept),
        "the commands stay in the person's own history"
    );
}

#[test]
fn killing_a_zsh_session_ends_what_it_runs() {
    let marker = format!("dawsha-zsh-test-{}", std::process::id());
    let mut session = zsh();
    completion(
        &mut session,
        &format!("sh -c 'sleep 120; : {marker}-back' &"),
    );
    session
        .write_input(format!("sh -c 'sleep 120; : {marker}-front'\r").as_bytes())
        .expect("type a long command");
    for part in ["back", "front"] {
        until("the program did not start", || {
            session.pump();
            running(&format!("{marker}-{part}")).then_some(())
        });
    }
    session.kill();
    until("a program outlived its session", || {
        (!running(&marker)).then_some(())
    });
    assert!(session.exit_code().is_some());
}

#[test]
fn shell_files_of_a_killed_supervisor_are_removed_by_the_next_one() {
    let mut sup = Supervisor::start();
    let mut client = sup.connect();
    spawn(&mut client, &["/bin/zsh", "-l"]);
    assert!(pump_until(
        &mut client,
        &mut Screens::default(),
        20,
        |screens| !screens.1.is_empty()
    ));
    let prefix = format!("dawsha-native-shell-{}-", sup.child.id());
    let left = || {
        std::fs::read_dir(std::env::temp_dir())
            .expect("temporary folder")
            .filter_map(Result::ok)
            .any(|entry| entry.file_name().to_string_lossy().starts_with(&prefix))
    };
    assert!(left(), "the session has its shell files");
    sup.child.kill().expect("kill supervisor");
    let _ = sup.child.wait();
    let _next = Supervisor::start();
    until("the old shell files were kept", || (!left()).then_some(()));
}
