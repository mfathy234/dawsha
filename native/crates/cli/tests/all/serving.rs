//! The app socket serves clients side by side, mission tool words reach the app, and secrets stay out of debug text.

use dawsha_cli::{send_request, PaneCredential, Reply, Request};
use interprocess::local_socket::{prelude::*, GenericNamespaced, Stream};
use std::sync::mpsc;
use std::time::Duration;

fn request(args: &[&str]) -> Request {
    Request {
        args: args.iter().map(|a| (*a).to_string()).collect(),
        cwd: "C:\\x".into(),
        tty: Some(false),
        pane: None,
    }
}

#[test]
fn a_silent_client_and_a_slow_command_do_not_hold_up_the_next_one() {
    let name = format!("dawsha-cli-serving-{}", crate::support::unique());
    let server = name.clone();
    std::thread::spawn(move || {
        let _ = dawsha_cli::serve(&server, |request| {
            if request.args.first().is_some_and(|a| a == "slow") {
                std::thread::sleep(Duration::from_secs(30));
            }
            Reply {
                ok: true,
                exit: 0,
                out: "done".into(),
            }
        });
    });
    let ns = dawsha_core::socket_name::private(&name)
        .expect("folder")
        .to_ns_name::<GenericNamespaced>()
        .expect("name");
    let mut silent = None;
    for _ in 0..50 {
        silent = Stream::connect(ns.clone()).ok();
        if silent.is_some() {
            break;
        }
        std::thread::sleep(Duration::from_millis(20));
    }
    assert!(silent.is_some(), "the server is up");
    let slow = name.clone();
    std::thread::spawn(move || send_request(&slow, &request(&["slow"])));
    let (sender, receiver) = mpsc::channel();
    let quick = name.clone();
    std::thread::spawn(move || sender.send(send_request(&quick, &request(&["ls"])).ok()));
    let reply = receiver
        .recv_timeout(Duration::from_secs(5))
        .expect("answered while others wait");
    assert_eq!(reply.map(|r| r.out), Some("done".to_string()));
}

#[test]
fn debug_text_never_holds_the_pane_secret() {
    let mut with_secret = request(&["agent", "list"]);
    with_secret.pane = Some(PaneCredential {
        id: "7".into(),
        token: "s3cret-value".into(),
    });
    let printed = format!("{with_secret:?} {with_secret:#?}");
    assert!(!printed.contains("s3cret-value"));
    assert!(printed.contains('7'));
}

#[test]
fn agent_and_mission_commands_never_start_the_app() {
    // A copy with no app beside it, so nothing can be started by this test.
    let folder =
        std::env::temp_dir().join(format!("dawsha-cli-alone-{}", crate::support::unique()));
    std::fs::create_dir_all(&folder).expect("folder");
    let cli = folder.join(if cfg!(windows) {
        "dawsha.exe"
    } else {
        "dawsha"
    });
    std::fs::copy(env!("CARGO_BIN_EXE_dawsha"), &cli).expect("copy");
    for words in [["missions", "list"], ["agent", "list"]] {
        let out = std::process::Command::new(&cli)
            .args(words)
            .env(
                "DAWSHA_NATIVE_CLI_PIPE",
                format!("dawsha-cli-nobody-{}", crate::support::unique()),
            )
            .output()
            .expect("run");
        assert_eq!(out.status.code(), Some(1));
        let reply: serde_json::Value = serde_json::from_slice(&out.stdout).expect("JSON");
        assert_eq!(reply["error"]["code"], "unavailable");
        assert_eq!(reply["error"]["message"], "Dawsha is not running.");
    }
    let _ = std::fs::remove_dir_all(&folder);
}

#[test]
fn past_the_client_limit_the_answer_is_too_busy_at_once() {
    let name = format!("dawsha-cli-busy-{}", crate::support::unique());
    let server = name.clone();
    std::thread::spawn(move || {
        let _ = dawsha_cli::serve(&server, |_| Reply {
            ok: true,
            exit: 0,
            out: "done".into(),
        });
    });
    let ns = dawsha_core::socket_name::private(&name)
        .expect("folder")
        .to_ns_name::<GenericNamespaced>()
        .expect("name");
    let mut silent = Vec::new();
    for _ in 0..500 {
        if silent.len() == dawsha_cli::MOST_CLIENTS {
            break;
        }
        match Stream::connect(ns.clone()) {
            Ok(stream) => silent.push(stream),
            Err(_) => std::thread::sleep(Duration::from_millis(10)),
        }
    }
    assert_eq!(silent.len(), dawsha_cli::MOST_CLIENTS);
    let (sender, receiver) = mpsc::channel();
    let extra = name.clone();
    std::thread::spawn(move || sender.send(send_request(&extra, &request(&["ls"]))));
    let reply = receiver
        .recv_timeout(Duration::from_secs(5))
        .expect("answered at once")
        .expect("a reply");
    assert!(!reply.ok);
    assert!(reply.out.contains("too busy"), "{}", reply.out);

    // The silent clients are given up, so their places come back while they are still connected.
    let until = std::time::Instant::now() + Duration::from_secs(20);
    while !send_request(&name, &request(&["ls"])).is_ok_and(|reply| reply.ok) {
        assert!(std::time::Instant::now() < until, "no place came back");
        std::thread::sleep(Duration::from_millis(250));
    }
    drop(silent);
}

#[test]
fn a_failed_accept_does_not_end_the_server() {
    let mut calls = 0;
    let mut handled = Vec::new();
    dawsha_cli::accept_each(
        || {
            calls += 1;
            match calls {
                1 => Err(std::io::Error::other("one bad connection")),
                _ => Ok(calls),
            }
        },
        |client| {
            handled.push(client);
            std::ops::ControlFlow::Break(())
        },
    );
    assert_eq!(handled, vec![2]);
}
