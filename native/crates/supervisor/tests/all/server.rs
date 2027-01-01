//! The milestone-1 promise: a window can disconnect and reconnect while sessions keep running.
use crate::common::{one_line, parts, OPEN_SHELL};
use dawsha_core::conn::Conn;
use dawsha_core::handshake::Credential;
use dawsha_core::message::Message;
use dawsha_supervisor::server::{connect, serve, Half};
use std::sync::mpsc::Receiver;
use std::time::{Duration, Instant};

fn until<T>(mut f: impl FnMut() -> Option<T>) -> T {
    let end = Instant::now() + Duration::from_secs(20);
    loop {
        if let Some(v) = f() {
            return v;
        }
        assert!(Instant::now() < end, "timed out");
    }
}

/// The messages of a window, read on a thread of their own, so that waiting for one that never comes ends.
fn inbox(mut reader: Conn<Half, std::io::Sink>) -> Receiver<Message> {
    let (tx, inbox) = std::sync::mpsc::channel();
    std::thread::spawn(move || {
        while let Ok(Some(message)) = reader.recv() {
            if tx.send(message).is_err() {
                return;
            }
        }
    });
    inbox
}

fn next(inbox: &Receiver<Message>) -> Option<Message> {
    inbox.recv_timeout(Duration::from_millis(100)).ok()
}

#[test]
fn sessions_survive_a_window_reconnect_and_old_windows_are_revoked() {
    let name = format!("dawsha-native-test-{}", std::process::id());
    let key = Credential([5u8; 32]);
    let (n, k) = (name.clone(), key.clone());
    std::thread::spawn(move || serve(&n, k, Duration::from_secs(60)).unwrap());
    let (r1, mut w1, g1) = until(|| connect(&name, key.clone()).ok());
    let r1 = inbox(r1);
    let (program, args) = parts(OPEN_SHELL);
    w1.send(&Message::Spawn {
        program,
        args,
        cols: 80,
        rows: 24,
        cwd: String::new(),
    })
    .unwrap();
    let session = until(|| match next(&r1) {
        Some(Message::Snapshot(s)) => Some(s.session),
        _ => None,
    });
    w1.send(&Message::Input {
        session,
        bytes: b"echo before-restart\r\n".to_vec(),
    })
    .unwrap();
    until(|| match next(&r1) {
        Some(Message::Delta(d)) if d.rows.iter().any(|(_, t)| t.contains("before-restart")) => {
            Some(())
        }
        _ => None,
    });

    let (r2, mut w2, g2) = connect(&name, key.clone()).unwrap();
    let r2 = inbox(r2);
    assert!(g2 > g1);
    let snap = until(|| match next(&r2) {
        Some(Message::Snapshot(s)) => Some(s),
        _ => None,
    });
    assert_eq!(snap.session, session);
    assert!(
        snap.lines.iter().any(|l| l.contains("before-restart")),
        "screen kept across reconnect"
    );
    until(|| (next(&r1)? == Message::Bye).then_some(()));

    // A pane made taller must tell the window, or everything drawn on the new rows is lost.
    w2.send(&Message::Resize {
        session,
        cols: 100,
        rows: 40,
    })
    .unwrap();
    until(|| match next(&r2) {
        Some(Message::Snapshot(s)) if (s.cols, s.rows) == (100, 40) => Some(()),
        _ => None,
    });

    w2.send(&Message::Input {
        session,
        bytes: b"echo after-restart\r\nexit 0\r\n".to_vec(),
    })
    .unwrap();
    until(|| match next(&r2) {
        Some(Message::Exit { session: s, code }) if s == session => Some(code),
        _ => None,
    });
    assert!(
        connect(&name, Credential([6u8; 32])).is_err(),
        "wrong credential is refused"
    );
}

#[test]
fn a_silent_client_does_not_block_the_next_window() {
    use interprocess::local_socket::{prelude::*, GenericNamespaced, Stream};
    let name = format!("dawsha-native-test-silent-{}", std::process::id());
    let key = Credential([9u8; 32]);
    let serve_name = name.clone();
    std::thread::spawn(move || serve(&serve_name, Credential([9u8; 32]), Duration::from_secs(30)));
    let silent = until(|| {
        Stream::connect(
            dawsha_core::socket_name::private(&name)
                .ok()?
                .to_ns_name::<GenericNamespaced>()
                .ok()?,
        )
        .ok()
    });
    let started = Instant::now();
    let (_, _, generation) = until(|| connect(&name, Credential(key.0)).ok());
    assert!(generation >= 1);
    assert!(
        started.elapsed() < Duration::from_secs(5),
        "the window waited for the silent client"
    );
    drop(silent);
}

#[test]
fn ask_spawn_returns_the_correlated_session_or_failure() {
    let name = format!("dawsha-native-test-ask-spawn-{}", std::process::id());
    let key = Credential([12u8; 32]);
    let serve_name = name.clone();
    std::thread::spawn(move || serve(&serve_name, key, Duration::from_secs(30)));
    let (mut reader, mut writer, _) = until(|| connect(&name, Credential([12u8; 32])).ok());
    let (program, args) = parts(&one_line("exit 0"));
    writer
        .send(&Message::SpawnAsk {
            request: 91,
            program: program.clone(),
            args: args.clone(),
            cols: 80,
            rows: 24,
            cwd: String::new(),
        })
        .expect("send ask spawn");
    let session = until(|| match reader.recv().ok()? {
        Some(Message::SpawnAskResult {
            request: 91,
            session,
        }) => Some(session),
        _ => None,
    });
    assert!(session.is_some());

    writer
        .send(&Message::SpawnAsk {
            request: 92,
            program,
            args,
            cols: 80,
            rows: 24,
            cwd: "C:\\no\\such\\folder".into(),
        })
        .expect("send failing ask spawn");
    let failed = until(|| match reader.recv().ok()? {
        Some(Message::SpawnAskResult {
            request: 92,
            session,
        }) => Some(session),
        _ => None,
    });
    assert_eq!(failed, None);
}

#[test]
fn sessions_start_in_the_chosen_folder_and_bad_folders_are_reported() {
    let name = format!("dawsha-native-test-cwd-{}", std::process::id());
    let key = Credential([7u8; 32]);
    let serve_name = name.clone();
    std::thread::spawn(move || serve(&serve_name, Credential([7u8; 32]), Duration::from_secs(30)));
    let (mut reader, mut writer, _) = until(|| connect(&name, Credential(key.0)).ok());
    let folder = std::env::temp_dir().join(format!("dawsha-cwd-{}", std::process::id()));
    std::fs::create_dir_all(&folder).expect("make folder");
    let spawn = |cwd: String| {
        let (program, args) = parts(&one_line(if cfg!(windows) { "cd" } else { "pwd" }));
        Message::Spawn {
            program,
            args,
            cols: 120,
            rows: 10,
            cwd,
        }
    };
    writer
        .send(&spawn(folder.display().to_string()))
        .expect("send");
    let marker = format!("dawsha-cwd-{}", std::process::id());
    let mut saw_folder = false;
    let end = Instant::now() + Duration::from_secs(15);
    while !saw_folder && Instant::now() < end {
        let lines: Vec<String> = match reader.recv() {
            Ok(Some(Message::Snapshot(s))) => s.lines,
            Ok(Some(Message::Delta(d))) => d.rows.into_iter().map(|(_, t)| t).collect(),
            Ok(Some(_)) => continue,
            _ => break,
        };
        saw_folder = lines.iter().any(|l| l.contains(&marker));
    }
    assert!(saw_folder, "cd printed the chosen folder");

    writer
        .send(&spawn("C:\\no\\such\\folder\\here".into()))
        .expect("send");
    let end = Instant::now() + Duration::from_secs(10);
    loop {
        assert!(Instant::now() < end, "no notice for a missing folder");
        if let Ok(Some(Message::Notice { text })) = reader.recv() {
            assert!(text.contains("does not exist"), "{text}");
            break;
        }
    }
    let _ = std::fs::remove_dir_all(&folder);
}
