//! A session on its own Claude account gets that account's folder and no other login, and only a window that reads
//! accounts is told about it.

use crate::common::{parts, Client, Supervisor};
use dawsha_core::ids::SessionId;
use dawsha_core::message::{window_features, Message, FEATURES, FEATURE_ACCOUNTS};
use std::time::{Duration, Instant};

/// Reads messages until `done` answers, and returns everything read on the way.
fn read_until(client: &Client, mut done: impl FnMut(&Message) -> bool) -> Vec<Message> {
    let mut seen = Vec::new();
    let end = Instant::now() + Duration::from_secs(20);
    loop {
        assert!(
            Instant::now() < end,
            "timed out after {} messages",
            seen.len()
        );
        if let Ok(message) = client.inbox.recv_timeout(Duration::from_millis(50)) {
            let last = done(&message);
            seen.push(message);
            if last {
                return seen;
            }
        }
    }
}

fn start(request: Option<u64>, home: &str) -> Message {
    // The key's value is not printed: a failure message must not show a login.
    let (program, args) = parts(if cfg!(windows) {
        &[
            "cmd.exe",
            "/k",
            "echo home=%CLAUDE_CONFIG_DIR%& if defined ANTHROPIC_API_KEY (echo key=kept) else (echo key=gone)",
        ]
    } else {
        &[
            "/bin/sh",
            "-c",
            "echo home=$CLAUDE_CONFIG_DIR; if [ -n \"$ANTHROPIC_API_KEY\" ]; then echo key=kept; else echo key=gone; fi; exec /bin/sh",
        ]
    });
    Message::SpawnAs {
        request,
        program,
        args,
        cols: 200,
        rows: 30,
        cwd: String::new(),
        claude_home: home.into(),
    }
}

fn homes(messages: &[Message]) -> Vec<(SessionId, String)> {
    messages
        .iter()
        .filter_map(|message| match message {
            Message::ClaudeHome { session, folder } => Some((*session, folder.clone())),
            _ => None,
        })
        .collect()
}

fn answered(message: &Message) -> bool {
    matches!(message, Message::Welcome { generation } if generation & FEATURES != 0)
}

#[test]
fn a_session_on_its_own_account_uses_only_that_accounts_folder() {
    std::env::set_var("ANTHROPIC_API_KEY", "from-the-environment");
    let sup = Supervisor::start();
    let folder = std::env::temp_dir().join(format!("dawsha-own-account-{}", std::process::id()));
    std::fs::create_dir_all(&folder).expect("make folder");
    let home = folder.display().to_string();

    let mut client = sup.connect();
    client
        .writer
        .send(&window_features(false, 8, 16))
        .expect("features");
    let greeting = read_until(&client, answered);
    assert!(
        matches!(greeting.last(), Some(Message::Welcome { generation }) if generation & FEATURE_ACCOUNTS != 0),
        "the supervisor says it takes accounts"
    );

    client
        .writer
        .send(&start(Some(7), &format!("{home}-gone")))
        .expect("send");
    read_until(&client, |message| {
        *message
            == Message::SpawnAskResult {
                request: 7,
                session: None,
            }
    });

    client.writer.send(&start(Some(8), &home)).expect("send");
    let mut text = String::new();
    let seen = read_until(&client, |message| {
        match message {
            Message::Snapshot(screen) => text.push_str(&screen.lines.join("\n")),
            Message::Delta(delta) => {
                for (_, row) in &delta.rows {
                    text.push_str(row);
                    text.push('\n');
                }
            }
            _ => {}
        }
        text.contains("key=gone") || text.contains("key=kept")
    });
    assert!(text.contains(&format!("home={home}")), "{text}");
    assert!(text.contains("key=gone"), "{text}");
    let told = homes(&seen);
    assert_eq!(told.len(), 1);
    assert_eq!(told[0].1, home);
    let at = |wanted: fn(&Message) -> bool| seen.iter().position(wanted);
    assert!(
        at(|m| matches!(m, Message::ClaudeHome { .. })) < at(|m| matches!(m, Message::Snapshot(_))),
        "the account is known before the session is shown"
    );

    // A window from before accounts would fail on the message, so it is never sent one.
    let mut old = sup.connect();
    old.writer
        .send(&Message::Welcome {
            generation: FEATURES,
        })
        .expect("features");
    let mut seen = read_until(&old, answered);
    let (program, args) = parts(if cfg!(windows) {
        &["cmd.exe", "/k", "echo plain"]
    } else {
        &["/bin/sh", "-c", "echo plain; exec /bin/sh"]
    });
    old.writer
        .send(&Message::Spawn {
            program,
            args,
            cols: 80,
            rows: 24,
            cwd: String::new(),
        })
        .expect("send");
    let first = told[0].0;
    seen.extend(read_until(
        &old,
        |message| matches!(message, Message::Snapshot(screen) if screen.session != first),
    ));
    assert_eq!(homes(&seen), vec![]);

    let mut again = sup.connect();
    again
        .writer
        .send(&window_features(false, 8, 16))
        .expect("features");
    let mut seen = read_until(&again, answered);
    again.writer.send(&Message::ListRecordings).expect("send");
    seen.extend(read_until(&again, |message| {
        matches!(message, Message::Recordings { .. })
    }));
    assert_eq!(homes(&seen), told, "a new window learns the account again");
    for session in seen.iter().filter_map(|message| match message {
        Message::Info { session, .. } => Some(*session),
        _ => None,
    }) {
        again.writer.send(&Message::Kill { session }).expect("kill");
    }
    let _ = std::fs::remove_dir_all(&folder);
}
