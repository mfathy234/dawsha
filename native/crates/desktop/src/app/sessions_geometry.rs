//! Where the Sessions layouts put their terminals: the Side panel's width, Calm focus and the
//! board's peek.

use super::sessions::{PANEL_RAIL, PEEK_HEAD, PEEK_REPLY};
use super::{App, Layout};
use crate::layout::{grid_fit, Rect};
use crate::panel::PanelTab;
use crate::sessions_prefs::{GridStyle, SideTab, PANEL_MIN, SESSION_MIN};
use crate::theme::{GAP, PANEL_WIDTH, PANE_PAD, RAIL};

impl App {
    /// The tab the panel shows: Work has nothing to show without the Orchestrator, so In this chat stands in for it.
    pub(crate) fn side_tab(&self) -> SideTab {
        match self.settings.sessions.panel_tab {
            SideTab::Work
                if self.orch_run_here().is_none() && !self.settings.orchestrator.enabled =>
            {
                SideTab::InChat
            }
            tab => tab,
        }
    }

    /// Whether the docked panel stands at the right: beside the sessions only, and the timeline anywhere.
    pub fn drawer_shown(&self) -> bool {
        self.panel.open
            && (self.panel.tab == PanelTab::Timeline
                || matches!(self.layout, Layout::Grid | Layout::Focus | Layout::Chat))
    }

    /// The docked session panel's width, narrowed so the sessions keep their least.
    pub fn drawer_width(&self) -> f32 {
        let most = self.window.width - RAIL - SESSION_MIN - 3.0 * GAP;
        self.settings.sessions.panel_width.min(most.max(PANEL_MIN))
    }

    /// The room the docked panel takes from the window.
    pub fn drawer_span(&self) -> f32 {
        match (self.drawer_shown(), self.panel.tab) {
            (false, _) => 0.0,
            (true, PanelTab::Timeline) => PANEL_WIDTH,
            (true, _) => self.drawer_width() + 2.0 * GAP,
        }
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
        self.settings.sessions.panel_open
            && !(self.drawer_shown() && room < SESSION_MIN + PANEL_MIN + GAP)
    }

    /// How much width the Side panel takes beside the session, its gap included.
    pub fn beside_width(&self, room: f32) -> f32 {
        if self.layout != Layout::Panel {
            return 0.0;
        }
        if !self.side_shown(room) {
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
