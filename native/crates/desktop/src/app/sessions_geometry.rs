//! Where the Sessions layouts put their terminals: the Side panel's width, Calm focus and the
//! board's peek.

use super::sessions::{PANEL_RAIL, PEEK_HEAD, PEEK_REPLY};
use super::{App, Layout};
use crate::layout::{grid_fit, Rect};
use crate::panel::PanelTab;
use crate::sessions_prefs::{GridStyle, SideTab, PANEL_MIN, SESSION_MIN};
use crate::theme::{GAP, PANE_PAD};

impl App {
    /// The tab the panel shows: Work has nothing to show without the Orchestrator, so In this chat stands in for it.
    /// Every session keeps the one it was left on.
    pub fn side_tab(&self) -> SideTab {
        let tab = match self.panes.get(self.focused) {
            Some(pane) => pane.mine.side.unwrap_or_default(),
            None => self.settings.sessions.panel_tab,
        };
        match tab {
            SideTab::Work
                if self.orch_run_here().is_none() && !self.settings.orchestrator.enabled =>
            {
                SideTab::InChat
            }
            tab => tab,
        }
    }

    /// Whether the docked panel stands at the right: beside the sessions only, and the timeline anywhere. In a column
    /// it shares with the database pane it is there only while it is the one in front.
    pub fn drawer_shown(&self) -> bool {
        self.drawer_open() && {
            let columns = self.columns();
            !columns.shared || !columns.db_front
        }
    }

    /// The docked session panel's width, narrowed so the sessions and the database pane keep their least.
    pub fn drawer_width(&self) -> f32 {
        self.columns().panel
    }

    /// The room the docked panel takes from the window.
    pub fn drawer_span(&self) -> f32 {
        self.columns().panel_span
    }

    /// The session tab a person can see now, in the Side panel layout or docked beside the sessions.
    pub(crate) fn side_tab_on_screen(&self) -> Option<SideTab> {
        let shown = if self.layout == Layout::Panel {
            self.side_shown(self.sessions_room())
        } else {
            self.drawer_shown() && self.panel.tab != PanelTab::Timeline
        };
        shown.then(|| self.side_tab())
    }

    /// Whether the Side panel is unfolded. It folds to its rail while the other panel leaves no room for both.
    pub fn side_shown(&self, room: f32) -> bool {
        self.side_shown_in(room, self.columns())
    }

    /// [`App::side_shown`] for a way the right side is shared that is already worked out. Beside the database pane
    /// the panel never folds to its rail: it stands beside it, or in one column behind or in front of it.
    pub(crate) fn side_shown_in(&self, room: f32, columns: super::db::Columns) -> bool {
        if columns.side {
            return !(columns.shared && columns.db_front);
        }
        let shared = self.drawer_open() || super::db::beside::open_here(self);
        self.settings.sessions.panel_open && !(shared && room < SESSION_MIN + PANEL_MIN + GAP)
    }

    /// Whether a panel or the database pane stands at the window's end, with a head of its own at the top.
    pub(crate) fn end_taken(&self) -> bool {
        self.drawer_shown()
            || self.beside_width(self.sessions_room()) > 0.0
            || self.db_pane_right() > 0.0
            || self.db_pane_fills()
    }

    /// How much width the Side panel takes beside the session, its gap included.
    pub fn beside_width(&self, room: f32) -> f32 {
        self.beside_width_in(room, self.columns())
    }

    /// [`App::beside_width`] for a way the right side is shared that is already worked out.
    pub(crate) fn beside_width_in(&self, room: f32, columns: super::db::Columns) -> f32 {
        if self.layout != Layout::Panel {
            return 0.0;
        }
        if columns.side {
            return if columns.shared && columns.db_front {
                0.0
            } else {
                columns.panel + GAP
            };
        }
        if !self.side_shown_in(room, columns) {
            return PANEL_RAIL + GAP;
        }
        let most = (room - SESSION_MIN - GAP).max(PANEL_MIN);
        self.settings.sessions.panel_width.min(most) + GAP
    }

    /// The pane in Calm focus's large spot (Dawsha 1's `resolveLargePane`).
    pub fn large_pane(&self) -> usize {
        let focused = self.focused.min(self.panes.len().saturating_sub(1));
        if self.settings.sessions.focus_moves_selected {
            return focused;
        }
        // The remembered pane stays large whichever of its tabs is in front.
        self.sessions
            .large
            .and_then(|id| self.panes.iter().find(|p| p.snapshot.session.0 == id))
            .map(super::tabs::group_of)
            .and_then(|group| {
                self.panes
                    .iter()
                    .position(|p| !p.behind && super::tabs::group_of(p) == group)
            })
            .unwrap_or(focused)
    }

    /// Whether pane `i` is on screen: a snoozed one waits in the sidebar.
    pub fn awake(&self, i: usize) -> bool {
        self.panes.get(i).is_some_and(|p| p.mine.snooze.is_none())
    }

    /// Where `count` grid panes stand, snoozed ones left out.
    pub fn grid_rects(&self, count: usize) -> Vec<Rect> {
        let (min_w, min_h) = (self.min_pane_width(), self.min_pane_height());
        if self.settings.sessions.grid_style == GridStyle::Focus {
            // Its place among the panes on screen, not among all of them.
            let before = (0..self.large_pane())
                .filter(|&i| self.awake(i) && !self.panes[i].behind)
                .count();
            let large = before.min(count.saturating_sub(1));
            let key = crate::splits::shape_key(2, count.saturating_sub(1), "b");
            let saved = self.settings.care.split(&key);
            let area = self.grid_area();
            let calm = crate::calm_layout::calm(count, large, area, GAP, min_w, min_h, &saved);
            if let Some(rects) = calm {
                return rects;
            }
        }
        grid_fit(count, self.grid_area(), GAP, min_w, min_h)
    }

    /// The pane the board peeks at, if it is still there.
    pub fn peeked(&self) -> Option<usize> {
        let id = self.sessions.peek?;
        self.panes.iter().position(|p| p.snapshot.session.0 == id)
    }

    /// The pane the person is looking at: the focused one while terminals are on screen, the peeked one on the board, and
    /// none on any other page. Only this one counts as seen.
    pub fn watched(&self) -> Option<usize> {
        if !self.window_focused || self.show_settings {
            return None;
        }
        match self.layout {
            Layout::Board => self.peeked(),
            Layout::Workshop => self.workshop_pane(),
            Layout::Grid | Layout::Focus | Layout::Panel | Layout::Chat => Some(self.focused),
            _ => None,
        }
    }

    /// What a session's card on Home says: a finished one is done until it was looked at.
    pub fn card_state(&self, pane: &crate::pane::Pane) -> crate::home::CardState {
        let clock = self.sidebar.clocks.get(&pane.snapshot.session.0);
        let done = clock.is_some_and(|c| c.state == crate::frame::model::State::Done);
        crate::home::card_state(pane.activity, done || pane.ended())
    }

    /// The board peek's width.
    pub fn peek_width(&self) -> f32 {
        ((self.window.width - self.sidebar_width()) * 0.42).clamp(320.0, 520.0)
    }

    /// The peeked terminal, as a pane rectangle: its body is what the peek leaves between its
    /// header and reply box.
    pub fn peek_rect(&self) -> Rect {
        let height = self.window.height - self.top_height();
        Rect {
            x: 0.0,
            y: 0.0,
            w: self.peek_width() - 2.0 * PANE_PAD,
            h: (height - PEEK_HEAD - PEEK_REPLY + crate::theme::PANE_HEADER).max(1.0),
        }
    }
}
