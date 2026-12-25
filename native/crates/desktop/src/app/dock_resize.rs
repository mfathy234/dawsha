//! Dragging the edge of the session's panel: docked beside the sessions, beside the one session of the Side panel
//! layout, and on the Orchestrator's page. One saved width serves all three.

use super::panes::resize_all;
use super::{App, Layout};
use crate::sessions_prefs::{
    DB_PANE_MAX, DB_PANE_MIN, PANEL_DEFAULT, PANEL_MAX, PANEL_MIN, SESSION_MIN,
};
use crate::theme::GAP;

/// The share of the window the Orchestrator's page gives the panel at most.
pub const PAGE_SHARE: f32 = 0.42;

/// What a person does with the panel's edge.
#[derive(Debug, Clone, Copy, PartialEq)]
pub enum DockMsg {
    /// The edge is held.
    Start,
    /// It moved this far since it was held.
    Drag(f32),
    /// It was let go.
    End,
    /// It was pressed twice: back to the first width.
    Reset,
}

/// The panel's and the database pane's widths when the edge was taken.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct Held {
    panel: f32,
    database: f32,
}

fn page(app: &App) -> bool {
    app.orch.open.is_some() || app.orch.morning.is_some()
}

/// The panel's width on screen now.
pub fn shown_width(app: &App) -> f32 {
    let wish = app.settings.sessions.panel_width;
    if page(app) {
        wish.min(app.window.width * PAGE_SHARE)
    } else if app.layout == Layout::Panel && app.columns().side {
        app.columns().panel
    } else if app.layout == Layout::Panel {
        let room = app.sessions_room();
        wish.min((room - SESSION_MIN - GAP).max(PANEL_MIN))
    } else {
        app.drawer_width()
    }
}

/// Whether the database pane stands right beside the docked panel, so the edge between them moves both.
fn neighbours(app: &App) -> bool {
    let columns = app.columns();
    !page(app)
        && (app.layout != Layout::Panel || columns.side)
        && super::db::beside::shown(app)
        && !columns.shared
        && !columns.fills
        && !app.db_pane_left()
}

fn dragged(app: &mut App, held: Held, delta: f32) {
    let wanted = (held.panel - delta).clamp(PANEL_MIN, PANEL_MAX);
    if neighbours(app) {
        // The terminals keep their width: what the panel gains the database gives.
        let both = held.panel + held.database;
        let panel = wanted
            .min(both - DB_PANE_MIN)
            .max(both - DB_PANE_MAX)
            .clamp(PANEL_MIN, PANEL_MAX);
        app.settings.sessions.panel_width = panel.round();
        let database = (both - panel.round()).clamp(DB_PANE_MIN, DB_PANE_MAX);
        if let Some(pane) = app.db_beside.as_mut() {
            pane.width = database;
        }
        return;
    }
    app.settings.sessions.panel_width = wanted.round();
    if !page(app) && app.columns().shared {
        if let Some(pane) = app.db_beside.as_mut() {
            pane.width = (held.panel - delta).clamp(DB_PANE_MIN, DB_PANE_MAX).round();
        }
    }
    // What the window cannot give is not kept as a wish.
    let shown = shown_width(app).round();
    app.settings.sessions.panel_width = shown.clamp(PANEL_MIN, PANEL_MAX);
}

fn keep(app: &mut App) {
    if let Some(pane) = app.db_beside.clone() {
        app.settings.sessions.db_pane.width = pane.width;
    }
    super::prefs::save_now(app);
    resize_all(app);
}

/// Applies one move of the edge. The terminals are fitted again when it is let go, not on every move.
pub(super) fn update(app: &mut App, message: DockMsg) {
    match message {
        DockMsg::Start => {
            app.sessions.dock = Some(Held {
                panel: shown_width(app),
                database: app.db_pane_width(),
            });
        }
        DockMsg::Drag(delta) => {
            if let Some(held) = app.sessions.dock {
                dragged(app, held, delta);
            }
        }
        DockMsg::End => {
            if app.sessions.dock.take().is_some() {
                keep(app);
            }
        }
        DockMsg::Reset => {
            app.sessions.dock = None;
            app.settings.sessions.panel_width = PANEL_DEFAULT;
            keep(app);
        }
    }
}
