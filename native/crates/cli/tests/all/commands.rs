//! CLI parsing, request validation, and fake-app protocol tests.

use dawsha_cli::{
    parse, send_request, validate_request, CliCommand, PaneCredential, Reply, Request,
    CREDENTIAL_MAX, MAX_REQUEST_BYTES,
};
use std::sync::atomic::{AtomicUsize, Ordering};
use std::time::Duration;

static NEXT: AtomicUsize = AtomicUsize::new(0);

fn unique_pipe() -> String {
    format!(
        "dawsha-native-cli-test-{}-{}",
        crate::support::unique(),
        NEXT.fetch_add(1, Ordering::Relaxed)
    )
}

#[test]
fn parses_session_commands_and_windows_paths() {
    assert_eq!(
        parse(
            &[".".into(), "--agent=codex".into(), "--here".into()],
            r"C:\repo"
        )
        .unwrap(),
        CliCommand::Start {
            target: None,
            path: Some(r"C:\repo".into()),
            agent: Some("codex".into()),
            here: true
        }
    );
    assert_eq!(
        parse(
            &[
                "start".into(),
                r"D:\src\tools".into(),
                "--agent".into(),
                "claude".into()
            ],
            r"C:\repo"
        )
        .unwrap(),
        CliCommand::Start {
            target: None,
            path: Some(r"D:\src\tools".into()),
            agent: Some("claude".into()),
            here: false
        }
    );
    assert_eq!(
        parse(
            &["resume".into(), "project".into(), "--last".into()],
            r"C:\repo"
        )
        .unwrap(),
        CliCommand::Resume {
            project: Some("project".into()),
            path: None,
            last: true,
            agent: None
        }
    );
    assert_eq!(
        parse(&["sessions".into(), "مشروع".into()], r"C:\repo").unwrap(),
        CliCommand::Sessions {
            project: Some("مشروع".into())
        }
    );
}

#[test]
fn parses_resume_paths_agents_and_open_layout_modes() {
    assert_eq!(
        parse(
            &[
                "resume".into(),
                r"D:\projects\دوشة".into(),
                "--last".into(),
                "--agent=codex".into()
            ],
            r"C:\work"
        )
        .unwrap(),
        CliCommand::Resume {
            project: None,
            path: Some(r"D:\projects\دوشة".into()),
            last: true,
            agent: Some("codex".into())
        }
    );
    assert_eq!(
        parse(
            &[
                "open".into(),
                "Morning".into(),
                "layout".into(),
                "--alongside".into()
            ],
            r"C:\work"
        )
        .unwrap(),
        CliCommand::OpenLayout {
            name: "Morning layout".into(),
            mode: Some("add".into())
        }
    );
    assert_eq!(
        parse(
            &["open".into(), "Morning".into(), "--replace".into()],
            r"C:\work"
        )
        .unwrap(),
        CliCommand::OpenLayout {
            name: "Morning".into(),
            mode: Some("replace".into())
        }
    );
}

#[test]
fn parses_add_and_rejects_conflicting_or_unexpected_options() {
    assert_eq!(
        parse(
            &[
                "add".into(),
                r"C:\repos\دوشة".into(),
                "--name".into(),
                "مشروع".into()
            ],
            r"C:\work"
        )
        .unwrap(),
        CliCommand::Add {
            path: r"C:\repos\دوشة".into(),
            name: Some("مشروع".into())
        }
    );
    assert_eq!(
        parse(
            &[
                "open".into(),
                "plan".into(),
                "--replace".into(),
                "--alongside".into()
            ],
            r"C:\work"
        )
        .unwrap_err(),
        "Use --replace or --alongside, not both."
    );
    assert_eq!(
        parse(
            &["resume".into(), "project".into(), "second".into()],
            r"C:\work"
        )
        .unwrap_err(),
        "Unexpected argument 'second'."
    );
}

#[test]
fn validates_pane_credentials_and_round_trips_through_a_fake_app() {
    assert!(validate_request(&Request {
        args: vec![],
        cwd: "C:\\مشروع".into(),
        tty: Some(true),
        pane: Some(PaneCredential {
            id: "a".into(),
            token: "b".into()
        })
    }));
    assert!(!validate_request(&Request {
        args: vec![],
        cwd: "x".into(),
        tty: None,
        pane: Some(PaneCredential {
            id: "x".repeat(CREDENTIAL_MAX + 1),
            token: String::new()
        })
    }));
    assert_eq!(MAX_REQUEST_BYTES, 512 * 1024);

    let name = unique_pipe();
    let server_name = name.clone();
    std::thread::spawn(move || {
        let _ = dawsha_cli::serve(&server_name, |request| Reply {
            ok: true,
            exit: 0,
            out: request.cwd,
        });
    });
    let request = Request {
        args: vec!["ls".into()],
        cwd: "C:\\مشروع".into(),
        tty: Some(true),
        pane: None,
    };
    let mut reply = None;
    for _ in 0..50 {
        if let Ok(value) = send_request(&name, &request) {
            reply = Some(value);
            break;
        }
        std::thread::sleep(Duration::from_millis(20));
    }
    assert_eq!(
        reply,
        Some(Reply {
            ok: true,
            exit: 0,
            out: "C:\\مشروع".into()
        })
    );
}
