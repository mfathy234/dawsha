//! Each pane's program starts with a random secret that only it and the attached window learn, also after a reconnect.
//! The assertions never print the secret.

use crate::common::{parts, Client, Screens, Supervisor};
use dawsha_core::ids::SessionId;
use dawsha_core::message::Message;
use std::collections::BTreeMap;
use std::time::{Duration, Instant};

/// Starts a shell that prints its secret and stays open.
fn spawn(client: &mut Client) {
    let (program, args) = parts(if cfg!(windows) {
        &["cmd.exe", "/q", "/k", "echo %DAWSHA_PANE_TOKEN%"]
    } else {
        &["/bin/sh", "-c", "echo $DAWSHA_PANE_TOKEN; exec /bin/sh"]
    });
    client
        .writer
        .send(&Message::Spawn {
            program,
            args,
            cols: 160,
            rows: 30,
            cwd: String::new(),
        })
        .expect("send spawn");
}

fn collect(
    client: &mut Client,
    screens: &mut Screens,
    tokens: &mut BTreeMap<SessionId, String>,
    done: impl Fn(&Screens, &BTreeMap<SessionId, String>) -> bool,
) {
    let end = Instant::now() + Duration::from_secs(20);
    while !done(screens, tokens) {
        assert!(Instant::now() < end, "the panes did not answer");
        match client.inbox.recv_timeout(Duration::from_millis(50)) {
            Ok(Message::PaneToken { session, token }) => {
                tokens.insert(session, token.hex());
            }
            Ok(other) => screens.take(other),
            Err(_) => {}
        }
    }
}

fn holds_token(screens: &Screens, tokens: &BTreeMap<SessionId, String>, at: usize) -> bool {
    screens.1.get(at).is_some_and(|id| {
        tokens
            .get(id)
            .is_some_and(|token| screens.text(*id).contains(token.as_str()))
    })
}

#[test]
fn each_pane_gets_its_own_secret_and_a_new_window_is_told_again() {
    let sup = Supervisor::start();
    let mut client = sup.connect();
    let mut screens = Screens::default();
    let mut tokens = BTreeMap::new();
    spawn(&mut client);
    spawn(&mut client);
    collect(&mut client, &mut screens, &mut tokens, |s, t| {
        holds_token(s, t, 0) && holds_token(s, t, 1)
    });
    let all: Vec<&String> = tokens.values().collect();
    assert_eq!(all.len(), 2);
    assert!(all[0] != all[1], "each pane has its own secret");
    assert!(all
        .iter()
        .all(|t| t.len() == 64 && t.bytes().all(|b| b.is_ascii_hexdigit())));

    let mut second = sup.connect();
    let mut again = BTreeMap::new();
    let mut fresh = Screens::default();
    collect(&mut second, &mut fresh, &mut again, |_, t| t.len() == 2);
    assert!(again == tokens, "a new window learns the same secrets");

    let log = std::fs::read_to_string(sup.home.join("supervisor.log")).unwrap_or_default();
    assert!(tokens.values().all(|t| !log.contains(t.as_str())));
}
