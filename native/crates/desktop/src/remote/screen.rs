//! Reading a pane's live screen for the phone, and typing into it behind the prompt guard.

use super::*;
use crate::app::App;
use crate::pane::Pane;
use dawsha_core::ids::SessionId;
use dawsha_core::style::{Color, BOLD, DIM, INVERSE, ITALIC, STRIKE, UNDERLINE};
use dawsha_remote::guard::{check_input, SessionScreen};
use dawsha_remote::GONE_TERMINAL;

/// The bottom rows of what the pane shows, without the empty rows under the last line.
pub fn session_tail(pane: &Pane) -> String {
    let lines = &pane.snapshot.lines;
    let used = lines
        .iter()
        .rposition(|line| !line.trim().is_empty())
        .map_or(0, |last| last + 1);
    let start = used.saturating_sub(24);
    lines.get(start..used).unwrap_or_default().join("\n")
}

fn live_agent<'a>(app: &'a App, id: &str) -> Option<&'a Pane> {
    let session = id.parse::<SessionId>().ok()?;
    app.panes.iter().find(|pane| {
        pane.snapshot.session == session && pane.kind.agent().is_some() && !pane.ended()
    })
}

/// Types `input` from a phone, unless it could answer a prompt the phone may not answer. The
/// text is sent now or not at all: it never waits in the queue for a lost supervisor link.
pub(super) fn write_input(app: &mut App, id: &str, input: &str) -> Result<(), String> {
    let gone = || GONE_TERMINAL.to_owned();
    if input.chars().count() > 4096 {
        return Err(gone());
    }
    let pane = live_agent(app, id).ok_or_else(gone)?;
    let session = pane.snapshot.session;
    let tail = session_tail(pane);
    let screen = SessionScreen {
        label: &pane.name,
        agent: pane.kind.agent().ok_or_else(gone)?,
        tail: &tail,
        blocked: pane.activity == Some(dawsha_status::rules::RuleState::Blocked),
        scrolled: pane.offset > 0,
    };
    check_input(screen, input, app.remote_permissions.get(), true)?;
    send_input(app, session, input.as_bytes().to_vec())
        .then_some(())
        .ok_or_else(gone)
}

/// Sends bytes to a session at once. False when the supervisor cannot be reached.
pub(super) fn send_input(app: &mut App, session: SessionId, bytes: Vec<u8>) -> bool {
    crate::pr_watch_ui::note_input(&mut app.pr_watch.typed, session, &bytes);
    app.link
        .as_ref()
        .is_some_and(|link| link.send(&dawsha_core::message::Message::Input { session, bytes }))
}

fn color(codes: &mut String, value: Color, lead: u8) {
    match value {
        Color::Default => {}
        Color::Indexed(index) => codes.push_str(&format!(";{lead};5;{index}")),
        Color::Rgb(r, g, b) => codes.push_str(&format!(";{lead};2;{r};{g};{b}")),
    }
}

/// One row as text with the escape sequences that give it its looks.
fn row(line: &str, runs: &[dawsha_core::style::Run]) -> String {
    let mut chars = line.chars();
    let mut out = String::new();
    for run in runs {
        let mut codes = String::from("0");
        for (flag, code) in [
            (BOLD, 1),
            (DIM, 2),
            (ITALIC, 3),
            (UNDERLINE, 4),
            (INVERSE, 7),
            (STRIKE, 9),
        ] {
            if run.look.flags & flag != 0 {
                codes.push_str(&format!(";{code}"));
            }
        }
        color(&mut codes, run.look.fg, 38);
        color(&mut codes, run.look.bg, 48);
        out.push_str(&format!("\u{1b}[{codes}m"));
        for _ in 0..run.len {
            // Spaces at the end of a row are trimmed from the text but keep their background.
            out.push(chars.next().filter(|c| !c.is_control()).unwrap_or(' '));
        }
    }
    out.push_str("\u{1b}[0m");
    out.extend(chars.filter(|c| !c.is_control()));
    out
}

pub(super) fn terminal_screen(app: &App, id: &str) -> Option<TerminalScreen> {
    let pane = live_agent(app, id)?;
    let snapshot = &pane.snapshot;
    let lines = snapshot
        .lines
        .iter()
        .enumerate()
        .map(|(index, line)| {
            row(
                line,
                snapshot.styles.get(index).map_or(&[][..], Vec::as_slice),
            )
        })
        .collect();
    let cursor = format!(
        "\u{1b}[{};{}H",
        u32::from(snapshot.cursor.row) + 1,
        u32::from(snapshot.cursor.col) + 1
    );
    Some(TerminalScreen {
        cols: snapshot.cols,
        rows: snapshot.rows,
        lines,
        cursor,
        info: session::terminal_json(app, pane),
    })
}
