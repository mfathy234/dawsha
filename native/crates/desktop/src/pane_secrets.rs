//! The secret each live pane was started with, as the supervisor told this window, and who a request from a pane is.

use crate::pane::{kind_of, Kind};
use dawsha_core::ids::SessionId;
use dawsha_core::message::Message;
use dawsha_core::pane_token::PaneToken;
use std::collections::BTreeMap;
use std::hint::black_box;

/// What an older supervisor leaves a pane without, said in words.
pub const NO_SECRET: &str = "This pane has no secret because an older Dawsha session supervisor is still running. Close every pane, quit Dawsha Native, and open it again after a minute.";

/// Who a pane is, once its secret checks out.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Identity {
    pub session: SessionId,
    pub agent: &'static str,
    pub cwd: String,
}

#[derive(Debug, Default, Clone)]
struct Record {
    token: Option<PaneToken>,
    kind: Option<Kind>,
    cwd: String,
}

/// Every live pane's facts, kept in step with the supervisor's messages. Secrets are never saved or printed.
#[derive(Debug, Default)]
pub struct PaneSecrets {
    records: BTreeMap<SessionId, Record>,
}

/// Compares every digit whatever the lengths, so timing does not tell how much was right.
fn same_secret(expected: &[u8], given: &[u8]) -> bool {
    let mut difference = u8::from(expected.len() != given.len());
    for (at, byte) in expected.iter().enumerate() {
        difference |= byte ^ given.get(at).copied().unwrap_or(0);
    }
    black_box(difference) == 0
}

impl PaneSecrets {
    /// Notes what a message says about a pane. A pane that ended loses its secret at once.
    pub fn observe(&mut self, message: &Message) {
        match message {
            Message::Info { session, command } => {
                self.records.entry(*session).or_default().kind = Some(kind_of(command));
            }
            Message::Started { session, cwd, .. } => {
                self.records.entry(*session).or_default().cwd = cwd.clone();
            }
            Message::PaneToken { session, token } => {
                self.records.entry(*session).or_default().token = Some(token.clone());
            }
            Message::Exit { session, .. } => {
                self.records.remove(session);
            }
            _ => {}
        }
    }

    /// Forgets everything, when the supervisor connection ends.
    pub fn clear(&mut self) {
        self.records.clear();
    }

    /// The live pane this id and secret belong to. Every pane is compared, so timing does not show which id exists.
    pub fn authenticate(&self, pane_id: &str, token: &str) -> Option<Identity> {
        let unknown = [b'-'; 64];
        let mut found = None;
        for (session, record) in &self.records {
            let id_matches = session.0.to_string() == pane_id;
            let expected = record.token.as_ref().map(PaneToken::hex);
            let expected = expected
                .as_ref()
                .filter(|_| id_matches)
                .map_or(&unknown[..], |hex| hex.as_bytes());
            let token_matches = same_secret(expected, token.as_bytes());
            if id_matches && token_matches {
                found = Some(Identity {
                    session: *session,
                    agent: record.kind.and_then(Kind::agent).unwrap_or("shell"),
                    cwd: record.cwd.clone(),
                });
            }
        }
        found
    }

    /// Whether the id names a live pane the supervisor never gave a secret for.
    pub fn lacks_secret(&self, pane_id: &str) -> bool {
        self.records
            .iter()
            .any(|(session, record)| session.0.to_string() == pane_id && record.token.is_none())
    }

    /// Replaces any live pane's secret found in a text, so no reply carries one.
    pub fn redact(&self, text: &str) -> String {
        self.records
            .values()
            .filter_map(|record| record.token.as_ref())
            .fold(text.to_string(), |text, token| {
                text.replace(&token.hex(), "[hidden]")
            })
    }
}
