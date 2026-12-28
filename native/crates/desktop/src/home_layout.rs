//! Home's arranged cards: which show, in what order and at what size, saved under `homeLayout` as the Dawsha 1
//! app saves it, and where each card stands on a grid of twelve, six or one column. Pure.

use crate::companion_prefs::Who;
use serde_json::{json, Value};

/// Columns of the widest grid.
pub const GRID_COLUMNS: u16 = 12;
const MAX_ROWS: u16 = 12;
const LAYOUT_VERSION: u64 = 2;

/// A card this window can draw: its title, what it shows, its default and smallest size, and the size it takes on a
/// narrower grid while it still has its default size.
#[derive(Debug, Clone, Copy)]
pub struct WidgetInfo {
    pub id: &'static str,
    pub title: &'static str,
    pub description: &'static str,
    pub w: u16,
    pub h: u16,
    min_w: u16,
    min_h: u16,
    narrow: Option<(u16, u16)>,
}

#[allow(clippy::too_many_arguments)]
const fn info(
    id: &'static str,
    title: &'static str,
    description: &'static str,
    (w, h): (u16, u16),
    (min_w, min_h): (u16, u16),
    narrow: Option<(u16, u16)>,
) -> WidgetInfo {
    WidgetInfo {
        id,
        title,
        description,
        w,
        h,
        min_w,
        min_h,
        narrow,
    }
}

/// Every card this window draws.
pub const WIDGETS: [WidgetInfo; 23] = [
    info("away", "While you were away", "What needs you, what went wrong and what got done since you left.", (12, 4), (4, 2), None),
    info("brief", "Brief", "Today at a glance: sessions, time worked, spend and changes.", (12, 2), (4, 2), None),
    info("summary", "Day summary", "Your day in words, an hour-by-hour chart, time per project, notes and a standup to copy.", (8, 7), (5, 4), None),
    info("week", "This week", "How this week compares to the last.", (4, 5), (3, 3), None),
    info("focus", "Focus timer", "A 25-minute focus timer with short breaks.", (3, 5), (2, 4), None),
    info("needs", "Needs you", "Sessions waiting on an answer, with quick replies.", (4, 3), (3, 2), None),
    info("sessions", "Live sessions", "Open sessions with their state and plan progress.", (4, 4), (3, 2), None),
    info("projects", "Projects", "Your projects with open sessions and today’s time.", (6, 6), (3, 3), None),
    info("todo", "To-do", "Your own to-dos next to the plans your agents are working through.", (5, 5), (3, 3), None),
    info("recap", "What I worked on", "Today’s sessions and commits.", (6, 6), (3, 3), None),
    info("prs", "Pull requests", "Pull requests that need you, wait on others or are ready to merge.", (6, 5), (3, 3), None),
    info("usage", "Usage", "Spend and tokens over the last 7 days.", (6, 5), (3, 3), None),
    info("scheduled", "Scheduled", "Upcoming scheduled runs and the prompt queue.", (3, 5), (2, 3), None),
    info("resume", "Pick up", "Recent conversations to resume.", (6, 5), (3, 3), None),
    info("actions", "Quick actions", "Start a session, resume, open the Board and more.", (3, 5), (2, 3), None),
    info("ports", "Dev ports", "The dev servers listening on this computer and who started them.", (4, 5), (3, 3), None),
    info("welcome", "Welcome", "Your greeting, what is happening now, today’s progress, limits and the one thing that needs you.", (7, 4), (6, 4), Some((6, 4))),
    info("limits", "Agent limits", "One card per installed agent with how much of its limit is used and when it resets.", (3, 5), (2, 3), Some((6, 3))),
    info("day", "Your day", "Each session as a bar across the hours, coloured by state, with a line at now.", (6, 5), (4, 4), Some((6, 5))),
    info("pr", "Pull request", "Your open pull request, from checks to review to merge.", (3, 3), (3, 3), Some((3, 3))),
    info("upnext", "Up next", "When your limits reset.", (3, 3), (2, 3), Some((3, 3))),
    info("pip", "Pip", "Your companion, big: what it is doing with your sessions, and its day of cheers, pets and naps.", (5, 4), (4, 4), Some((6, 5))),
    info("tokens", "Tokens today", "Tokens by hour today, with the current hour highlighted.", (7, 5), (4, 3), Some((6, 4))),
];

/// The card called `id`, when this window draws it.
pub fn widget_info(id: &str) -> Option<&'static WidgetInfo> {
    WIDGETS.iter().find(|item| item.id == id)
}

/// The cards that are drawn as parts of the hero over the grid, not as cards on it.
pub const HERO: [&str; 2] = ["welcome", "pip"];

/// The title of the card `id` as it reads to the person: the companion's card carries the companion's name.
pub fn widget_title(id: &str, who: Who) -> &str {
    if id == "pip" {
        who.name()
    } else {
        widget_info(id).map_or(id, |info| info.title)
    }
}

/// One placed card: its name and its size in columns and rows.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct HomeWidget {
    pub id: String,
    pub w: u16,
    pub h: u16,
}

/// The saved arrangement. Cards only Dawsha 1 draws are kept as they were.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct HomeLayout {
    pub widgets: Vec<HomeWidget>,
    pub compact: bool,
    pub open_on_start: bool,
    /// The "While you were away" card stands over the rest, so it is on unless it was taken off.
    pub away: bool,
}

/// A ready-made layout to start from.
#[derive(Debug, Clone, Copy)]
pub struct Preset {
    pub id: &'static str,
    pub title: &'static str,
    cards: &'static [(&'static str, u16, u16)],
}

impl Preset {
    pub fn widgets(&self) -> Vec<HomeWidget> {
        self.cards
            .iter()
            .map(|&(id, w, h)| HomeWidget {
                id: id.to_string(),
                w,
                h,
            })
            .collect()
    }
}

const fn made(
    id: &'static str,
    title: &'static str,
    cards: &'static [(&'static str, u16, u16)],
) -> Preset {
    Preset { id, title, cards }
}

/// Dawsha 1's five layouts, each made of the cards this window draws and filling its rows without holes.
pub const PRESETS: [Preset; 5] = [
    made(
        "board",
        "Board",
        &[
            ("welcome", 7, 4),
            ("pip", 5, 4),
            ("limits", 3, 6),
            ("day", 6, 6),
            ("needs", 3, 3),
            ("pr", 3, 3),
            ("upnext", 3, 4),
            ("tokens", 9, 4),
        ],
    ),
    made(
        "overview",
        "Overview",
        &[
            ("brief", 12, 2),
            ("summary", 8, 7),
            ("needs", 4, 3),
            ("sessions", 4, 4),
            ("todo", 5, 5),
            ("week", 4, 5),
            ("focus", 3, 5),
            ("projects", 6, 6),
            ("recap", 6, 6),
            ("prs", 6, 5),
            ("usage", 6, 5),
            ("resume", 6, 5),
            ("scheduled", 3, 5),
            ("actions", 3, 5),
            ("ports", 12, 4),
        ],
    ),
    made(
        "focus",
        "Focus",
        &[
            ("brief", 12, 2),
            ("needs", 4, 4),
            ("sessions", 5, 4),
            ("focus", 3, 4),
            ("todo", 8, 5),
            ("actions", 4, 5),
        ],
    ),
    made(
        "review",
        "Review",
        &[
            ("brief", 12, 2),
            ("prs", 7, 6),
            ("needs", 5, 6),
            ("recap", 7, 6),
            ("resume", 5, 6),
        ],
    ),
    made(
        "planning",
        "Planning",
        &[
            ("summary", 8, 7),
            ("week", 4, 7),
            ("todo", 6, 6),
            ("projects", 6, 6),
            ("scheduled", 4, 4),
            ("usage", 8, 4),
        ],
    ),
];

/// The layout called `id`.
pub fn preset(id: &str) -> Option<&'static Preset> {
    PRESETS.iter().find(|preset| preset.id == id)
}

impl Default for HomeLayout {
    /// The Board preset.
    fn default() -> Self {
        Self {
            widgets: PRESETS[0].widgets(),
            compact: false,
            open_on_start: true,
            away: true,
        }
    }
}

fn size_in(value: Option<&Value>, min: u16, max: u16, fallback: u16) -> u16 {
    value
        .and_then(Value::as_f64)
        .filter(|number| number.is_finite())
        .map_or(fallback, |number| {
            number.round().clamp(f64::from(min), f64::from(max)) as u16
        })
}

impl HomeLayout {
    /// Reads the saved value; anything unreadable gives the default.
    pub fn from_value(value: &Value) -> Self {
        let compact = value.get("density").and_then(Value::as_str) == Some("compact");
        let open_on_start = value.get("openOnStart").and_then(Value::as_bool) != Some(false);
        let away = value.get("awayCard").and_then(Value::as_bool) != Some(false);
        let Some(list) = value.get("widgets").and_then(Value::as_array) else {
            return Self {
                compact,
                open_on_start,
                away,
                ..Self::default()
            };
        };
        let mut widgets: Vec<HomeWidget> = Vec::new();
        for item in list {
            let Some(id) = item.get("id").and_then(Value::as_str) else {
                continue;
            };
            if id == "away" || widgets.iter().any(|seen| seen.id == id) || widgets.len() >= 64 {
                continue;
            }
            let (min_w, min_h, w, h) = widget_info(id).map_or((1, 1, 6, 4), |info| {
                (info.min_w, info.min_h, info.w, info.h)
            });
            widgets.push(HomeWidget {
                id: id.to_string(),
                w: size_in(item.get("w"), min_w, GRID_COLUMNS, w),
                h: size_in(item.get("h"), min_h, MAX_ROWS, h),
            });
        }
        Self {
            widgets,
            compact,
            open_on_start,
            away,
        }
    }

    /// Whether Home is the first thing shown: asked for, with a project, and not switched off by
    /// `DAWSHA_HOME_ON_START=0`.
    pub fn opens_at_start(&self, has_project: bool, switch: Option<&str>) -> bool {
        self.open_on_start && has_project && switch != Some("0")
    }

    /// The value saved under `homeLayout`.
    pub fn to_value(&self) -> Value {
        json!({
            "widgets": self.widgets.iter()
                .map(|item| json!({ "id": item.id, "w": item.w, "h": item.h }))
                .collect::<Vec<_>>(),
            "density": if self.compact { "compact" } else { "comfortable" },
            "openOnStart": self.open_on_start,
            "awayCard": self.away,
            "version": LAYOUT_VERSION,
        })
    }

    /// Without the card `id`.
    pub fn without(&self, id: &str) -> Self {
        let mut next = self.clone();
        next.away &= id != "away";
        next.widgets.retain(|item| item.id != id);
        next
    }

    /// With the card `id` added at the end at its default size.
    pub fn with(&self, id: &str) -> Self {
        let mut next = self.clone();
        if id == "away" {
            next.away = true;
        } else if let Some(info) = widget_info(id) {
            if !next.widgets.iter().any(|item| item.id == id) {
                next.widgets.push(HomeWidget {
                    id: id.to_string(),
                    w: info.w,
                    h: info.h,
                });
            }
        }
        next
    }

    /// With the card `id` standing where the card `target` stands now.
    pub fn moved(&self, id: &str, target: &str) -> Self {
        let mut next = self.clone();
        let at = |wanted: &str| self.widgets.iter().position(|item| item.id == wanted);
        if let (Some(from), Some(to)) = (at(id), at(target)) {
            if from != to {
                let item = next.widgets.remove(from);
                next.widgets.insert(to, item);
            }
        }
        next
    }

    /// With the card `id` at `w` by `h`, kept inside its smallest size and the grid.
    pub fn resized(&self, id: &str, w: i32, h: i32) -> Self {
        let mut next = self.clone();
        let Some(info) = widget_info(id) else {
            return next;
        };
        let fit =
            |value: i32, min: u16, max: u16| value.clamp(i32::from(min), i32::from(max)) as u16;
        if let Some(item) = next.widgets.iter_mut().find(|item| item.id == id) {
            item.w = fit(w, info.min_w, GRID_COLUMNS);
            item.h = fit(h, info.min_h, MAX_ROWS);
        }
        next
    }

    /// With the cards of the preset `id`; the density and "Open Home at start" stay.
    pub fn with_preset(&self, id: &str) -> Self {
        let mut next = self.clone();
        if let Some(preset) = preset(id) {
            next.widgets = preset.widgets();
        }
        next
    }

    /// Whether the card `id` is on Home.
    pub fn has(&self, id: &str) -> bool {
        (id == "away" && self.away) || self.widgets.iter().any(|item| item.id == id)
    }

    /// The cards that stand on the grid: all but the hero's.
    pub fn below_hero(&self) -> Self {
        HERO.iter().fold(self.clone(), |next, id| next.without(id))
    }

    /// With the card `id` this many places earlier or later among the cards on the grid.
    pub fn stepped(&self, id: &str, by: i32) -> Self {
        let known = self.below_hero().known();
        let Some(from) = known.iter().position(|item| *item == id) else {
            return self.clone();
        };
        let to = (from as i32)
            .saturating_add(by)
            .clamp(0, known.len() as i32 - 1) as usize;
        self.moved(id, known[to])
    }

    /// The ids of the cards this window draws, in order.
    pub fn known(&self) -> Vec<&'static str> {
        self.widgets
            .iter()
            .filter_map(|item| widget_info(&item.id).map(|info| info.id))
            .collect()
    }

    /// The cards this window can add.
    pub fn hidden(&self) -> Vec<&'static WidgetInfo> {
        WIDGETS.iter().filter(|info| !self.has(info.id)).collect()
    }
}

/// Columns of the grid at this content width.
pub fn columns_for(width: f32) -> u16 {
    if width >= 840.0 {
        GRID_COLUMNS
    } else if width >= 640.0 {
        6
    } else {
        1
    }
}

/// Where a card stands: its first column and row, and how many of each it covers.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Cell {
    pub col: u16,
    pub row: u16,
    pub span: u16,
    pub rows: u16,
}

fn size_on(item: &HomeWidget, info: &WidgetInfo, columns: u16) -> (u16, u16) {
    let narrow = info.narrow.filter(|_| columns < GRID_COLUMNS);
    let rows = match narrow {
        Some((_, rows)) if item.w == info.w && item.h == info.h => rows,
        _ => item.h,
    };
    let span = match narrow {
        Some((width, _)) if item.w == info.w => {
            if columns == 1 {
                1
            } else {
                width.min(columns)
            }
        }
        _ if columns >= GRID_COLUMNS => item.w.min(columns),
        _ if columns == 1 => 1,
        _ => ((item.w * columns + GRID_COLUMNS / 2) / GRID_COLUMNS).clamp(1, columns),
    };
    (span, rows.max(1))
}

/// Widens cards into the empty columns to their right, so a narrower grid leaves no hole in a row.
pub fn filled(mut cards: Vec<(&'static str, Cell)>, columns: u16) -> Vec<(&'static str, Cell)> {
    let mut order: Vec<usize> = (0..cards.len()).collect();
    order.sort_by_key(|&i| std::cmp::Reverse(cards[i].1.col));
    for i in order {
        loop {
            let cell = cards[i].1;
            let next = cell.col + cell.span;
            let taken = cards.iter().any(|(_, other)| {
                next >= other.col
                    && next < other.col + other.span
                    && cell.row < other.row + other.rows
                    && other.row < cell.row + cell.rows
            });
            if next >= columns || taken {
                break;
            }
            cards[i].1.span += 1;
        }
    }
    cards
}

/// Places the cards this window draws, in order, each at the first free place from the top (dense rows).
pub fn place(layout: &HomeLayout, columns: u16) -> Vec<(&'static str, Cell)> {
    place_sized(layout, columns, |_| None)
}

/// [`place`] with another height for the cards `rows_of` names.
pub fn place_sized(
    layout: &HomeLayout,
    columns: u16,
    rows_of: impl Fn(&str) -> Option<u16>,
) -> Vec<(&'static str, Cell)> {
    let columns = columns.max(1);
    let mut placed: Vec<(&'static str, Cell)> = Vec::new();
    for item in &layout.widgets {
        let Some(info) = widget_info(&item.id) else {
            continue;
        };
        let (span, rows) = size_on(item, info, columns);
        let rows = rows_of(info.id).unwrap_or(rows);
        let free = |col: u16, row: u16| {
            !placed.iter().any(|(_, other)| {
                col < other.col + other.span
                    && other.col < col + span
                    && row < other.row + other.rows
                    && other.row < row + rows
            })
        };
        let mut row = 0;
        let col = loop {
            if let Some(col) = (0..=columns - span).find(|&col| free(col, row)) {
                break col;
            }
            row += 1;
        };
        placed.push((
            info.id,
            Cell {
                col,
                row,
                span,
                rows,
            },
        ));
    }
    placed
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_saved_layout_keeps_every_card_under_the_hero() {
        let saved = json!({ "version": 2, "widgets": [
            { "id": "welcome", "w": 7, "h": 4 },
            { "id": "limits", "w": 3, "h": 6 },
            { "id": "pip", "w": 5, "h": 4 },
            { "id": "day", "w": 6, "h": 6 },
            { "id": "old-card", "w": 2, "h": 2 },
        ]});
        let layout = HomeLayout::from_value(&saved);
        assert_eq!(layout.widgets.len(), 5);
        assert_eq!(layout.to_value()["widgets"], saved["widgets"]);
        assert!(layout.has("welcome") && layout.has("pip"));
        assert_eq!(layout.below_hero().known(), ["limits", "day"]);
        assert_eq!(
            layout.stepped("day", -1).below_hero().known(),
            ["day", "limits"]
        );
        assert!(!layout.without("pip").has("pip"));
        assert!(layout.without("pip").with("pip").has("pip"));
    }
}
