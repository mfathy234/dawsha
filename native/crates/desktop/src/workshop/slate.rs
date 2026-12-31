//! The board in the person's own office. It has three pages: the open items of the team board, the person's own
//! open tasks, and the agents with how far their tasks are. It only shows what the app already holds; nothing here
//! loads or changes a task.

use super::blocks::{chance, Blocks, Place};
use super::card_print::{around, seen, spare, BODY};
use super::labels::{printed, Label, Lens};
use super::math::{project, M4};
use super::stage::View;
use super::world::World;
use crate::ui::{fit_width, Role};
use iced::{Color, Rectangle};

/// The most rows a page shows; with more than that the last one says how many are left.
pub const ROWS: usize = 8;
/// The board on the wall: from its left to its right, its top, and how far its face stands in the room.
const SIDES: (f32, f32) = (-109.8, -46.2);
const TOP: f32 = 34.8;
const FACE: f32 = 1.1;
/// The heading and a row: how high the words are, and how far their top is under the top of the board; the rows
/// follow each other this far apart.
const HEAD: (f32, f32) = (1.6, 0.5);
const ROW: (f32, f32) = (1.4, 3.0);
const PITCH: f32 = 2.0;
/// Where the title of a row starts, what the words at its right may take, and how long the bar of an agent is.
const TITLE: f32 = 4.2;
const SIDE: f32 = 17.0;
const BAR: f32 = 10.0;
/// The smallest row that can be read, in pixels.
const SMALLEST: f32 = 7.0;
const CHALK: Color = Color::from_rgb8(0xe9, 0xf1, 0xec);
const FAINT: Color = Color::from_rgb8(0x9f, 0xb4, 0xab);
const TRACK: u32 = 0x35_423e;
const STROKE: u32 = 0x8f_a39b;
const DONE: u32 = 0x34_d399;
const NEEDS: u32 = 0xf5_9a55;
/// Where the person looks for the page to count as before them, and how near and straight.
pub const MIDDLE: (f32, f32) = (-78.0, FACE);
pub const NEAR: (f32, f32) = (84.0, 0.62);

/// What the board shows.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub enum Page {
    /// The open items of the team board of the project.
    #[default]
    Board,
    /// The person's own open tasks.
    Mine,
    Agents,
}

impl Page {
    pub const ALL: [Self; 3] = [Self::Board, Self::Mine, Self::Agents];

    pub fn name(self) -> &'static str {
        match self {
            Self::Board => "Board",
            Self::Mine => "My tasks",
            Self::Agents => "Agents",
        }
    }

    /// What it says when it has nothing.
    fn empty(self) -> &'static str {
        match self {
            Self::Board => "Nothing to show. The Board page loads it",
            Self::Mine => "You have no open tasks",
            Self::Agents => "No agent is at work",
        }
    }

    pub fn next(self) -> Self {
        match self {
            Self::Board => Self::Mine,
            Self::Mine => Self::Agents,
            Self::Agents => Self::Board,
        }
    }

    /// The page the board opens with: the one the person chose, or the first that has something.
    pub fn first(chosen: Option<Self>, counts: [usize; 3]) -> Self {
        let filled = Self::ALL
            .into_iter()
            .zip(counts)
            .find(|(_, count)| *count > 0);
        chosen.unwrap_or(filled.map_or(Self::Agents, |(page, _)| page))
    }
}

/// One task or agent.
#[derive(Debug, Clone, PartialEq, Default)]
pub struct Row {
    /// The colour of its state, or of the agent's project.
    pub mark: u32,
    pub title: String,
    /// Its state, or who has it.
    pub side: String,
    /// How far an agent's tasks are, and whether it waits for the person.
    pub share: Option<f32>,
    pub needs: bool,
}

/// One page as it is shown.
#[derive(Debug, Clone, PartialEq, Default)]
pub struct Slate {
    pub page: Page,
    /// How many there are, also those that have no row.
    pub count: usize,
    pub rows: Vec<Row>,
}

impl Slate {
    /// The page with as many of `all` as fit; one row less where the last line has to say how many are left.
    pub fn of(page: Page, mut all: Vec<Row>) -> Self {
        let count = all.len();
        all.truncate(if count > ROWS { ROWS - 1 } else { count });
        Self {
            page,
            count,
            rows: all,
        }
    }

    /// "and 12 more", when not all have a row.
    fn more(&self) -> Option<String> {
        let left = self.count - self.rows.len().min(self.count);
        (left > 0).then(|| format!("and {left} more"))
    }

    fn heading(&self) -> String {
        match self.count {
            0 => self.page.name().to_string(),
            count => format!("{}  {count}", self.page.name()),
        }
    }
}

/// Whether the rows can be read through this lens in a picture `high` pixels high. Then they are printed; from
/// farther away the board shows strokes.
pub fn reads(lens: &M4, high: f32) -> bool {
    let middle = (SIDES.0 + SIDES.1) / 2.0;
    let upper = project(lens, [middle, TOP - 8.0, FACE]);
    let lower = project(lens, [middle, TOP - 8.0 - ROW.0, FACE]);
    upper
        .zip(lower)
        .is_some_and(|(upper, lower)| (lower.1 - upper.1) * high >= SMALLEST)
}

/// Whether a place of the picture is on the board.
pub fn holds(lens: &Lens<'_>, at: iced::Point) -> bool {
    let ends = [[SIDES.0, TOP - 19.2, FACE], [SIDES.1, TOP, FACE]];
    around(lens, &ends).is_some_and(|board| board.contains(at))
}

/// How far under the top of the board the words of row `at` start.
fn under(at: usize) -> f32 {
    ROW.1 + at as f32 * PITCH
}

/// The marks, bars and, from too far to read, the strokes of the page.
pub fn draw(out: &mut Blocks, slate: &Slate, read: bool) {
    let here = &Place::HERE;
    for (at, row) in slate.rows.iter().enumerate() {
        let middle = TOP - under(at) - ROW.0 * 0.6;
        let mark = [SIDES.0 + 1.6, middle - 0.6, FACE, 1.2, 1.2, 0.2];
        out.lit(here, mark, row.mark);
        if let Some(share) = row.share {
            let from = SIDES.1 - 1.6 - BAR;
            out.solid(here, [from, middle - 0.4, FACE - 0.1, BAR, 0.8, 0.2], TRACK);
            if share > 0.0 {
                let color = if row.needs { NEEDS } else { DONE };
                let part = BAR * share.min(1.0);
                out.lit(
                    here,
                    [from, middle - 0.4, FACE + 0.1, part, 0.8, 0.2],
                    color,
                );
            }
        }
        if !read {
            let long = 13.0 + chance(at as f32 + 3.0) * 12.0;
            let stroke = [SIDES.0 + TITLE, middle - 0.35, FACE, long, 0.7, 0.2];
            out.lit(here, stroke, STROKE);
        }
    }
}

/// Where in the picture those are who may stand before the board.
fn covers(lens: &Lens<'_>, world: &World, view: &View) -> Vec<Rectangle> {
    if lens.inside.is_none() {
        return Vec::new();
    }
    let (wide, high) = if world.crew.tall { BODY.0 } else { BODY.1 };
    let [rx, _, rz] = lens.sight.right;
    let all = world.crew.everybody(&view.rooms, &world.plan);
    let near = all.into_iter().filter(|(_, [x, _, _])| *x < 0.0);
    let ends = near.map(|(_, [x, _, z])| {
        [
            [x - rx * wide, 0.0, z - rz * wide],
            [x + rx * wide, high, z + rz * wide],
        ]
    });
    ends.filter_map(|ends| around(lens, &ends)).collect()
}

/// One line of the board.
struct Line<'a> {
    words: &'a str,
    /// From where to where it may reach, from the left of the board.
    reach: (f32, f32),
    /// How high it is and how far its top is under the top of the board.
    face: (f32, f32),
    ink: Color,
    /// Whether it ends at the right of its reach.
    ends: bool,
}

fn line(lens: &Lens<'_>, covers: &[Rectangle], line: &Line<'_>) -> Option<Label> {
    let (from, to) = (SIDES.0 + line.reach.0, SIDES.0 + line.reach.1);
    let (top, low) = (TOP - line.face.1, TOP - line.face.1 - line.face.0 * 1.2);
    let corner = |x: f32, y: f32| seen(lens, [x, y, FACE + 0.2]);
    let (tl, tr) = (corner(from, top)?, corner(to, top)?);
    let (bl, br) = (corner(from, low)?, corner(to, low)?);
    let (left, right) = (tl.x.max(bl.x), tr.x.min(br.x));
    let (upper, lower) = (tl.y.max(tr.y), bl.y.min(br.y));
    if right - left < 4.0 || lower - upper < 3.0 {
        return None;
    }
    let px = (lower - upper) / 1.2;
    let whole = Rectangle::new(
        iced::Point::new(left, upper),
        iced::Size::new(right - left, lower - upper),
    );
    let within = covers.iter().try_fold(whole, spare)?;
    let role = Role::Label;
    let words = fit_width(line.words, whole.width * role.metrics().0 / px, role, None);
    let at = iced::Point::new(if line.ends { right } else { left }, upper);
    Some(printed(words, at, px, within, line.ink).ending(line.ends))
}

/// The words of the page, printed on the board for whoever is near enough to read them.
pub fn prints(lens: &Lens<'_>, world: &World, view: &View) -> Vec<Label> {
    if !reads(&lens.sight.lens, lens.bounds.height) {
        return Vec::new();
    }
    let slate = &view.slate;
    let covers = covers(lens, world, view);
    let wide = SIDES.1 - SIDES.0;
    let heading = slate.heading();
    let mut lines = vec![Line {
        words: &heading,
        reach: (1.6, wide - 1.6),
        face: HEAD,
        ink: FAINT,
        ends: false,
    }];
    for (at, row) in slate.rows.iter().enumerate() {
        let face = (ROW.0, under(at));
        // The bar of an agent stands at the right; what is said of it comes before the bar.
        let end = wide - 1.6 - row.share.map_or(0.0, |_| BAR + 1.4);
        let side = if row.side.is_empty() { 0.0 } else { SIDE };
        lines.push(Line {
            words: &row.title,
            reach: (TITLE, end - side - 1.0),
            face,
            ink: CHALK,
            // Words read from right to left end at the right of their place.
            ends: crate::arabic_rows::is_rtl(&row.title),
        });
        lines.push(Line {
            words: &row.side,
            reach: (end - side, end),
            face,
            ink: FAINT,
            ends: true,
        });
    }
    let last = slate.more();
    let last = last
        .as_deref()
        .or(slate.rows.is_empty().then(|| slate.page.empty()));
    if let Some(words) = last {
        lines.push(Line {
            words,
            reach: (TITLE, wide - 1.6),
            face: (ROW.0, under(slate.rows.len())),
            ink: FAINT,
            ends: false,
        });
    }
    let shown = lines.iter().filter(|line| !line.words.is_empty());
    shown.filter_map(|one| line(lens, &covers, one)).collect()
}

#[cfg(test)]
mod tests {
    use super::*;

    fn rows(count: usize) -> Vec<Row> {
        let row = |at: usize| Row {
            title: format!("Task {at}"),
            ..Row::default()
        };
        (0..count).map(row).collect()
    }

    #[test]
    fn the_board_opens_on_the_first_page_that_has_something_unless_the_person_chose() {
        assert_eq!(Page::first(None, [3, 5, 2]), Page::Board);
        assert_eq!(Page::first(None, [0, 5, 2]), Page::Mine);
        assert_eq!(Page::first(None, [0, 0, 2]), Page::Agents);
        assert_eq!(Page::first(None, [0, 0, 0]), Page::Agents);
        assert_eq!(Page::first(Some(Page::Mine), [3, 0, 2]), Page::Mine);
        let round = Page::Board.next().next().next();
        assert_eq!(round, Page::Board);
    }

    #[test]
    fn a_page_shows_what_fits_and_says_how_many_are_left() {
        let all = Slate::of(Page::Mine, rows(ROWS));
        assert_eq!((all.rows.len(), all.more()), (ROWS, None));
        let long = Slate::of(Page::Mine, rows(20));
        assert_eq!(long.rows.len(), ROWS - 1);
        assert_eq!(long.more().as_deref(), Some("and 13 more"));
        assert_eq!(long.heading(), "My tasks  20");
        assert_eq!(Slate::of(Page::Board, Vec::new()).heading(), "Board");
    }
}
