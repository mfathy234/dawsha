//! The end of a terminal whose view is scrolled back. Its state and its questions are down there, not in the older
//! rows on screen.

use super::App;
use crate::pane::Pane;
use dawsha_core::ids::SessionId;
use dawsha_core::message::Message;

/// Marks a request as one of these; the rest of it is the session.
const LIVE_REQUEST: u64 = 1 << 62;
/// The other kinds of request use the highest bit.
const OTHER: u64 = 1 << 63;
const ROWS: u32 = 60;

pub(super) fn is_answer(request: u64) -> bool {
    request & (LIVE_REQUEST | OTHER) == LIVE_REQUEST
}

/// Whether what `pane` does now cannot be read yet.
pub(super) fn unknown(pane: &Pane) -> bool {
    pane.offset > 0 && pane.live.is_none()
}

/// Asks for the end of every agent's terminal that is scrolled back.
pub(super) fn ask(app: &mut App) {
    let sessions: Vec<SessionId> = app
        .panes
        .iter()
        .filter(|pane| pane.offset > 0 && pane.kind.agent().is_some() && !pane.ended())
        .map(|pane| pane.snapshot.session)
        .collect();
    for session in sessions {
        app.send(Message::ReadTail {
            session,
            lines: ROWS,
            request: LIVE_REQUEST | session.0,
        });
    }
}

/// The view of the pane at `index` moved.
pub(super) fn scrolled(app: &mut App, index: usize) {
    let pane = &mut app.panes[index];
    if pane.offset == 0 {
        pane.live = None;
    } else if pane.live.is_none() {
        ask(app);
    }
}

pub(super) fn arrived(app: &mut App, request: u64, text: &str) {
    let session = SessionId(request & !LIVE_REQUEST);
    let pane = app
        .panes
        .iter_mut()
        .find(|pane| pane.snapshot.session == session);
    if let Some(pane) = pane.filter(|pane| pane.offset > 0) {
        pane.live = Some(text.split('\n').map(str::to_string).collect());
    }
}

#[cfg(test)]
mod tests {
    use crate::app::{apply, App};
    use dawsha_core::ids::SessionId;
    use dawsha_core::message::Message;
    use dawsha_core::snapshot::{Cursor, Snapshot};
    use dawsha_status::rules::detect_permission_prompt;

    #[test]
    fn a_scrolled_back_agent_is_read_at_the_end_of_its_terminal() {
        let mut app = App::new(None, String::new(), crate::settings::Settings::default());
        let session = SessionId(1);
        let command = "claude".to_string();
        apply::apply(&mut app, Message::Info { session, command });
        let older = Snapshot {
            session,
            generation: 1,
            seq: 0,
            cols: 80,
            rows: 4,
            lines: vec!["an older row".to_string()],
            styles: Vec::new(),
            cursor: Cursor { row: 0, col: 0 },
        };
        apply::apply(&mut app, Message::Snapshot(older));
        apply::apply(&mut app, Message::Scrolled { session, offset: 9 });
        assert!(super::unknown(&app.panes[0]));

        let text = "Do you want to proceed?\n\u{276f} 1. Yes\n  2. No\n\nEsc to cancel";
        super::arrived(&mut app, super::LIVE_REQUEST | 1, text);
        assert!(!super::unknown(&app.panes[0]));
        let tail = crate::pane::status_tail(app.panes[0].live_lines());
        assert!(detect_permission_prompt(&tail, "claude"), "{tail}");

        apply::apply(&mut app, Message::Scrolled { session, offset: 0 });
        assert_eq!(app.panes[0].live_lines(), ["an older row"]);
    }
}
