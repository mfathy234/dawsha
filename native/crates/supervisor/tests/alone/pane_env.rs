//! A pane's program starts with Dawsha's markers and without another agent session's markers, and the window learns
//! the process and folder the pane was started with.

use crate::common::{one_line, parts, Screens, Supervisor};
use dawsha_core::message::Message;
use std::time::{Duration, Instant};

#[test]
fn panes_get_dawsha_markers_drop_inherited_agent_markers_and_report_their_launch() {
    std::env::set_var("CLAUDECODE", "1");
    std::env::set_var("CLAUDE_CODE_SESSION_ID", "outer-session");
    let sup = Supervisor::start();
    let mut client = sup.connect();
    let folder = std::env::temp_dir().join(format!("dawsha-pane-env-{}", std::process::id()));
    std::fs::create_dir_all(&folder).expect("make folder");
    let (program, args) = parts(&one_line(if cfg!(windows) {
        "set CLAUDE & set DAWSHA & cd"
    } else {
        "env | grep ^CLAUDE; env | grep ^DAWSHA; pwd"
    }));
    client
        .writer
        .send(&Message::Spawn {
            program,
            args,
            cols: 160,
            rows: 40,
            cwd: folder.display().to_string(),
        })
        .expect("send spawn");

    let mut screens = Screens::default();
    let mut launch = None;
    let end = Instant::now() + Duration::from_secs(20);
    let text = loop {
        assert!(
            Instant::now() < end,
            "the pane did not print its environment"
        );
        if let Ok(message) = client.inbox.recv_timeout(Duration::from_millis(50)) {
            match message {
                Message::Started {
                    session,
                    pid,
                    started_at,
                    cwd,
                } => launch = Some((session, pid, started_at, cwd)),
                other => screens.take(other),
            }
        }
        let text = match screens.1.first() {
            Some(id) => screens.text(*id),
            None => String::new(),
        };
        if text.contains("DAWSHA_PANE_ID=") && text.contains(&folder.display().to_string()) {
            break text;
        }
    };
    let _ = std::fs::remove_dir_all(&folder);
    // The pane's secret is in the printed environment and must not reach a failure message.
    let text: String = text
        .lines()
        .filter(|line| !line.contains("DAWSHA_PANE_TOKEN"))
        .collect::<Vec<_>>()
        .join("\n");

    assert!(text.contains("DAWSHA_ENV=1"), "{text}");
    assert!(!text.contains("CLAUDECODE="), "{text}");
    assert!(!text.contains("CLAUDE_CODE_SESSION_ID="), "{text}");

    let (session, pid, started_at, cwd) = launch.expect("the window was told the pane's launch");
    let pane_id = text
        .split("DAWSHA_PANE_ID=")
        .nth(1)
        .map(|rest| {
            rest.chars()
                .take_while(char::is_ascii_digit)
                .collect::<String>()
        })
        .unwrap_or_default();
    assert_eq!(pane_id, session.0.to_string());
    assert!(pid > 0, "the process id is reported");
    assert!(started_at > 0, "the start time is reported");
    assert_eq!(cwd, folder.display().to_string());
}
