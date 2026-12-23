//! A request is a pane's own only with that pane's id and secret, and a pane that ended has none.

use dawsha_core::ids::SessionId;
use dawsha_core::message::Message;
use dawsha_core::pane_token::PaneToken;
use dawsha_desktop::pane_secrets::PaneSecrets;

#[test]
fn id_and_secret_must_both_match_a_live_pane() {
    let mut panes = PaneSecrets::default();
    for n in [1u8, 2] {
        let session = SessionId(u64::from(n));
        panes.observe(&Message::Info {
            session,
            command: "codex".into(),
        });
        panes.observe(&Message::Started {
            session,
            pid: 1,
            started_at: 1,
            cwd: "C:\\x".into(),
        });
        panes.observe(&Message::PaneToken {
            session,
            token: PaneToken::new([n; 32]),
        });
    }
    let one = PaneToken::new([1; 32]).hex();
    let found = panes.authenticate("1", &one).expect("pane 1");
    assert_eq!((found.session, found.agent), (SessionId(1), "codex"));
    assert!(panes.authenticate("2", &one).is_none());
    assert!(panes.authenticate("1", &one[..63]).is_none());
    assert!(panes.authenticate("1", "").is_none());
    assert!(panes.authenticate("3", &one).is_none());
    assert!(!format!("{panes:?}").contains(&one));
    assert!(!panes.redact(&format!("x {one} y")).contains(&one));
    panes.observe(&Message::Exit {
        session: SessionId(1),
        code: Some(0),
    });
    assert!(panes.authenticate("1", &one).is_none());
}
