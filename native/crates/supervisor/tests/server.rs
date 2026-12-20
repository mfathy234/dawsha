//! The milestone-1 promise: a window can disconnect and reconnect while sessions keep running.
use dawsha_core::handshake::Credential;
use dawsha_core::message::Message;
use dawsha_supervisor::server::{connect, serve};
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

#[test]
fn sessions_survive_a_window_reconnect_and_old_windows_are_revoked() {
    let name = format!("dawsha-native-test-{}", std::process::id());
    let key = Credential([5u8; 32]);
    let (n, k) = (name.clone(), key.clone());
    std::thread::spawn(move || serve(&n, k, Duration::from_secs(60)).unwrap());
    let (mut r1, mut w1, g1) = until(|| connect(&name, key.clone()).ok());
    w1.send(&Message::Spawn {
        program: "cmd.exe".into(),
        args: vec!["/q".into(), "/k".into()],
        cols: 80,
        rows: 24,
    })
    .unwrap();
    let session = until(|| match r1.recv().unwrap() {
        Some(Message::Snapshot(s)) => Some(s.session),
        _ => None,
    });
    w1.send(&Message::Input {
        session,
        bytes: b"echo before-restart\r\n".to_vec(),
    })
    .unwrap();
    until(|| match r1.recv().unwrap() {
        Some(Message::Delta(d)) if d.rows.iter().any(|(_, t)| t.contains("before-restart")) => {
            Some(())
        }
        _ => None,
    });

    let (mut r2, mut w2, g2) = connect(&name, key.clone()).unwrap();
    assert!(g2 > g1);
    let snap = until(|| match r2.recv().unwrap() {
        Some(Message::Snapshot(s)) => Some(s),
        _ => None,
    });
    assert_eq!(snap.session, session);
    assert!(
        snap.lines.iter().any(|l| l.contains("before-restart")),
        "screen kept across reconnect"
    );
    assert_eq!(until(|| r1.recv().ok()), Some(Message::Bye));

    w2.send(&Message::Input {
        session,
        bytes: b"echo after-restart\r\nexit 0\r\n".to_vec(),
    })
    .unwrap();
    until(|| match r2.recv().unwrap() {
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
    let silent =
        until(|| Stream::connect(name.clone().to_ns_name::<GenericNamespaced>().ok()?).ok());
    let started = Instant::now();
    let (_, _, generation) = until(|| connect(&name, Credential(key.0)).ok());
    assert!(generation >= 1);
    assert!(
        started.elapsed() < Duration::from_secs(5),
        "the window waited for the silent client"
    );
    drop(silent);
}
