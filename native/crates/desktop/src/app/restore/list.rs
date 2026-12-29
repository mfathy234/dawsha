//! The list of open panes as it is to be saved: those on screen and those still to come, each at
//! its place, so a save made before all are back says the same as the one restored from.

use super::{folder_of, started_as, Phase, WAITING};
use crate::app::{App, Layout};
use crate::restore::{Saved, SavedPane};
use dawsha_core::ids::SessionId;

struct Entry {
    /// None while the pane is not on screen.
    session: Option<SessionId>,
    place: usize,
    rank: u64,
    pane: SavedPane,
}

pub(super) fn current(app: &App) -> Saved {
    let restoring = app.restore.phase != Phase::Done;
    let mut groups = Vec::new();
    let mut entries = on_screen(app, &mut groups);
    let mut coming = coming(app, &groups);
    coming.sort_by_key(|entry| entry.place);
    if restoring {
        unfront(&mut entries, &coming);
        entries.extend(coming);
        entries.sort_by_key(|entry| entry.place);
    } else {
        for entry in coming {
            entries.insert(entry.place.min(entries.len()), entry);
        }
    }
    number(&mut entries);
    let at = |session: SessionId| {
        entries
            .iter()
            .position(|entry| entry.session == Some(session))
    };
    let focused = app.panes.get(app.focused).map(|pane| pane.snapshot.session);
    let (focus, large) = if restoring {
        (app.restore.saved.focus, app.restore.saved.large)
    } else {
        let large = app.sessions.large.map(SessionId).and_then(at);
        (focused.and_then(at).unwrap_or(0), large)
    };
    Saved {
        focus,
        large,
        view: match app.layout {
            Layout::Focus => Some("focus".to_string()),
            _ => None,
        },
        failures: app.restore.failures,
        drawers: crate::app::drawer::remembered(app),
        panes: entries.into_iter().map(|entry| entry.pane).collect(),
    }
}

/// The panes on screen in their order; `groups` collects the grid places they stand in.
fn on_screen(app: &App, groups: &mut Vec<SessionId>) -> Vec<Entry> {
    app.panes
        .iter()
        .map(|pane| {
            let session = pane.snapshot.session;
            let group = crate::app::tabs::group_of(pane);
            let at = groups.iter().position(|g| *g == group).unwrap_or_else(|| {
                groups.push(group);
                groups.len() - 1
            });
            let place = app.restore.places.get(&session).copied();
            Entry {
                session: Some(session),
                place: place.unwrap_or(usize::MAX),
                rank: pane.rank.0,
                pane: SavedPane {
                    kind: pane.kind,
                    folder: folder_of(pane),
                    session: started_as(pane).or_else(|| app.restore.origin.get(&session).copied()),
                    conversation: pane.agent_session.clone(),
                    name: pane.mine.name.clone(),
                    tag: pane.mine.tag.map(|tag| tag.id().to_string()),
                    starred: pane.mine.starred,
                    tab: Some((at, !pane.behind)),
                    chat: app.chat.shown(session),
                    of_run: app
                        .orchestrator
                        .run_of(session)
                        .is_some_and(|place| place.run.is_open()),
                    rank: None,
                    place: pane.place.clone(),
                    handed: pane.handed,
                    capped: pane.capped,
                    account: pane.account.clone(),
                },
            }
        })
        .collect()
}

/// The panes not on screen: still to start, on their way, or left out.
fn coming(app: &App, groups: &[SessionId]) -> Vec<Entry> {
    let restore = &app.restore;
    restore
        .wanted
        .iter()
        .chain(restore.asked.values())
        .chain(restore.arriving.values())
        .chain(&restore.held)
        .map(|(place, pane)| {
            let mut pane = pane.clone();
            // It keeps its place beside the tabs of its pane that already are on screen.
            pane.tab = pane.tab.map(|(at, front)| {
                let shown = restore.boxes.get(&at);
                let shown = shown.and_then(|group| groups.iter().position(|g| g == group));
                (shown.unwrap_or(WAITING + at), front)
            });
            Entry {
                session: None,
                place: *place,
                rank: pane.rank.map_or(u64::MAX, u64::from),
                pane,
            }
        })
        .collect()
}

/// While the tab that was in front is still to come, the ones standing in for it are not saved so.
fn unfront(shown: &mut [Entry], coming: &[Entry]) {
    let fronted = coming.iter().filter_map(|entry| match entry.pane.tab {
        Some((at, true)) => Some(at),
        _ => None,
    });
    for at in fronted {
        for entry in shown.iter_mut() {
            if entry.pane.tab == Some((at, true)) {
                entry.pane.tab = Some((at, false));
            }
        }
    }
}

/// Numbers the panes from one in the order of their names' numbers, which new session ids follow.
fn number(entries: &mut [Entry]) {
    let mut order: Vec<usize> = (0..entries.len()).collect();
    order.sort_by_key(|&i| entries[i].rank);
    for (rank, i) in (1..).zip(order) {
        entries[i].pane.rank = Some(rank);
    }
}
