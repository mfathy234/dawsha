//! The room the database pane, the docked panel and the terminals share: side by side while all three keep their least
//! width, and one column with a switch at its top when they cannot.

use super::beside::{fit_width, open_here};
use crate::app::{App, Layout};
use crate::layout::Rect;
use crate::panel::PanelTab;
use crate::sessions_prefs::{DB_PANE_MAX, DB_PANE_MIN, PANEL_MAX, PANEL_MIN, SESSION_MIN};
use crate::theme::{GAP, PANEL_WIDTH, RAIL};

/// The height the switch of a shared column takes above what it shows, its gap included.
pub const SWITCH: f32 = 32.0 + GAP;

/// The row of a pane whose database did not connect, its header and frame included, and what Details adds.
const DOWN: f32 = crate::ui::pane::PANE_HEADER + 40.0 + 2.0;
const DOWN_ERROR_SHORT: f32 = 48.0;
/// The longest error, in bytes, that takes the short room.
const SHORT_ERROR: usize = 200;
/// The room under the line for a longer error, which scrolls.
const DOWN_ERROR: f32 = 128.0;

/// The width of the timeline's card: its panel never changes width.
const TIMELINE: f32 = PANEL_WIDTH - 2.0 * GAP;

/// How the right side of the window is shared.
#[derive(Debug, Clone, Copy, Default, PartialEq)]
pub struct Columns {
    /// The database pane's width.
    pub db: f32,
    /// The docked panel's width.
    pub panel: f32,
    /// The room the database pane takes from the terminals, its gap included; nothing while it is not on screen.
    pub db_span: f32,
    /// The room the docked panel takes from the window; nothing while it is not on screen.
    pub panel_span: f32,
    /// Whether the two share one column.
    pub shared: bool,
    /// Whether the database pane is the one in front of a shared column.
    pub db_front: bool,
    /// Whether the database pane has the terminals' room as well.
    pub fills: bool,
    /// Whether the panel is the Side panel layout's own, which stands inside the sessions' room.
    pub side: bool,
}

impl App {
    /// Whether the docked panel is open on this page, in front or not.
    pub(crate) fn drawer_open(&self) -> bool {
        self.panel.open
            && (self.panel.tab == PanelTab::Timeline
                || matches!(self.layout, Layout::Grid | Layout::Focus | Layout::Chat))
    }

    fn panel_span_of(&self, width: f32) -> f32 {
        if self.panel.tab == PanelTab::Timeline {
            PANEL_WIDTH
        } else {
            width + 2.0 * GAP
        }
    }

    /// The docked panel's width with no database pane beside it.
    fn panel_alone(&self) -> f32 {
        if self.panel.tab == PanelTab::Timeline {
            return TIMELINE;
        }
        let most = self.window.width - RAIL - SESSION_MIN - 3.0 * GAP;
        self.settings.sessions.panel_width.min(most.max(PANEL_MIN))
    }

    /// How the right side is shared while the projects list is `sidebar` wide.
    pub(crate) fn columns_at(&self, sidebar: f32) -> Columns {
        let drawer = self.drawer_open();
        let here = self.db_beside.as_ref().filter(|_| open_here(self));
        // A pane that is only a row under the terminals takes no column.
        let Some(pane) = here.filter(|_| self.db.pane.down.is_none()) else {
            let db = if here.is_some() {
                (self.window.width - sidebar - 2.0 * GAP).max(1.0)
            } else {
                0.0
            };
            let panel = if drawer { self.panel_alone() } else { 0.0 };
            return Columns {
                db,
                panel,
                panel_span: if drawer {
                    self.panel_span_of(panel)
                } else {
                    0.0
                },
                db_front: here.is_some(),
                ..Columns::default()
            };
        };
        let room = self.window.width - sidebar - 2.0 * GAP;
        let fills = pane.large || !(0..self.panes.len()).any(|i| self.awake(i));
        // The Side panel layout's own panel shares the right side by the same rules as the docked one.
        let side = !drawer && self.layout == Layout::Panel && self.settings.sessions.panel_open;
        // What the panel takes beyond its width: its gap, and as a docked panel its outer edge too.
        let extra = if side { GAP } else { 2.0 * GAP };
        if !drawer && !side {
            let db = if fills {
                room.max(1.0)
            } else {
                fit_width(pane.width, room)
            };
            return Columns {
                db,
                db_span: if fills { 0.0 } else { db + GAP },
                fills,
                db_front: true,
                ..Columns::default()
            };
        }
        let (least, most) = if self.panel.tab == PanelTab::Timeline {
            (TIMELINE, TIMELINE)
        } else {
            (PANEL_MIN, PANEL_MAX)
        };
        let wish = self.settings.sessions.panel_width.clamp(least, most);
        let span_of = |panel: f32| if side { 0.0 } else { self.panel_span_of(panel) };
        if fills {
            let panel = wish.min((room - extra - DB_PANE_MIN).max(least));
            let taken = if side { panel + GAP } else { span_of(panel) };
            return Columns {
                db: (room - taken).max(1.0),
                panel,
                panel_span: span_of(panel),
                fills,
                db_front: true,
                side,
                ..Columns::default()
            };
        }
        let free = room - SESSION_MIN - GAP - extra;
        if free >= DB_PANE_MIN + least {
            let db = pane
                .width
                .clamp(DB_PANE_MIN, DB_PANE_MAX)
                .min(free - wish)
                .max(DB_PANE_MIN);
            let panel = wish.min(free - db).max(least);
            return Columns {
                db,
                panel,
                db_span: db + GAP,
                panel_span: span_of(panel),
                db_front: true,
                side,
                ..Columns::default()
            };
        }
        let column = pane
            .width
            .max(wish)
            .min(room - SESSION_MIN - extra)
            .max(PANEL_MIN);
        let front = !self.db.pane.behind;
        let panel = if most == least { TIMELINE } else { column };
        Columns {
            db: column,
            panel,
            db_span: if front { column + GAP } else { 0.0 },
            panel_span: if front { 0.0 } else { span_of(panel) },
            shared: true,
            db_front: front,
            fills: false,
            side,
        }
    }

    /// How the right side is shared now.
    pub fn columns(&self) -> Columns {
        self.columns_at(self.sidebar_width())
    }

    /// Whether the database pane has the terminals' room as well: made large, or no terminal is there to stand beside.
    pub(crate) fn db_pane_fills(&self) -> bool {
        self.db_beside.is_some() && open_here(self) && self.columns().fills
    }

    /// The pane's width on screen.
    pub fn db_pane_width(&self) -> f32 {
        if super::beside::shown(self) {
            self.columns().db
        } else {
            0.0
        }
    }

    /// The room the pane takes from the terminals, its gap included.
    pub fn db_pane_span(&self) -> f32 {
        self.columns().db_span
    }

    /// Whether the pane stands left of the terminals now: in a shared column it is at the panel's side.
    pub fn db_pane_left(&self) -> bool {
        self.db_beside.as_ref().is_some_and(|pane| pane.left)
            && self.db.pane.down.is_none()
            && !self.columns().shared
    }

    /// The height the pane takes as a row under the terminals; nothing while it is a column or not on screen.
    pub(crate) fn db_pane_row(&self) -> f32 {
        let Some(down) = self.db.pane.down.as_ref().filter(|_| open_here(self)) else {
            return 0.0;
        };
        let error = down.error.as_str();
        if !self.db.pane.details {
            DOWN
        } else if error.len() <= SHORT_ERROR && !error.contains('\n') {
            DOWN + DOWN_ERROR_SHORT
        } else {
            DOWN + DOWN_ERROR
        }
    }

    /// The same room when the pane stands at the window's right, for what keeps to that corner, with the Side panel
    /// layout's own panel beside it.
    pub fn db_pane_right(&self) -> f32 {
        if self.db_pane_left() {
            0.0
        } else {
            self.db_pane_span() + self.panel_beside_db()
        }
    }

    /// The room of the Side panel layout's own panel when it stands at the right of the pane.
    fn panel_beside_db(&self) -> f32 {
        let columns = self.columns();
        if columns.side && !(columns.shared && columns.db_front) {
            columns.panel + GAP
        } else {
            0.0
        }
    }

    /// Where the pane stands in the area the terminals are placed in.
    pub fn db_pane_rect(&self) -> Option<Rect> {
        if !super::beside::shown(self) {
            return None;
        }
        let row = self.db_pane_row();
        if row > 0.0 {
            let area = self.grid_area();
            let room = self.sessions_room();
            return Some(Rect {
                x: 0.0,
                y: area.y + area.h + GAP,
                // The Side panel layout's own panel stands in the same room, down to its foot.
                w: (room - self.beside_width(room)).max(1.0),
                h: row,
            });
        }
        let columns = self.columns();
        // In the Side panel layout the panel stands at its right, inside the same room.
        let panel = self.panel_beside_db();
        let room =
            self.window.width - self.sidebar_width() - columns.panel_span - 2.0 * GAP - panel;
        // The pane starts at the top edge the tab strip and the panel start at.
        let top = if columns.shared { SWITCH } else { 0.0 };
        Some(Rect {
            x: if self.db_pane_left() || columns.fills {
                0.0
            } else {
                (room - columns.db).max(0.0)
            },
            y: top,
            w: columns.db,
            h: (self.window.height - self.top_height() - 2.0 * GAP - top).max(1.0),
        })
    }

    /// The number in the pane's title: one more than the last terminal's.
    pub fn db_pane_number(&self) -> usize {
        (0..self.panes.len())
            .map(|i| crate::app::tabs::number(self, i))
            .max()
            .unwrap_or(0)
            + 1
    }
}
