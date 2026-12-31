//! The themes that look like a thing on a desk or a wall. Here are Notebook's rules, coil and lined terminal, and the
//! line round the sheets and buttons of all of them; Chalkboard and Cork board are in `boards`, Front
//! page and Pixel in `printed` and `shape`. What is on is set once for each picture of the window, so text roles can ask without a look.

use super::look::Look;
use super::tokens::{R_CONTROL, R_PILL};
use crate::settings::Settings;
use crate::settings_terminal::RowSpace;
use crate::theme::lantern::{Member, Pen, Writing};
use iced::advanced::renderer::{Quad, Renderer as _};
use iced::border::Radius;
use iced::mouse;
use iced::widget::canvas::{self, Cache, Frame, LineCap, Path, Stroke};
use iced::widget::{Canvas, Space};
use iced::{Border, Color, Element, Length, Padding, Point, Rectangle, Renderer, Theme};
use std::cell::Cell;

mod boards;
mod printed;
mod shape;
mod tab;
pub use boards::{chalked, hatched, mount, note, pins, struck, under, Pin};
use boards::{lay_cork, pin_sheets, sunk};
pub use printed::{arrow, dotted, meter, pane_head, tick, Meter, ARROW};
pub use shape::shape_of;
pub use tab::{open_tab, OpenTab};

/// What the window is made of on a theme that looks like a thing.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Stuff {
    /// Notebook.
    Paper,
    /// Chalkboard, and the white board of its light side.
    Slate,
    /// Cork board.
    Cork,
    /// Front page.
    News,
    /// Pixel.
    Pixel,
}

impl Member {
    pub const fn stuff(self) -> Option<Stuff> {
        match self {
            Member::Notebook => Some(Stuff::Paper),
            Member::Chalkboard => Some(Stuff::Slate),
            Member::Corkboard => Some(Stuff::Cork),
            Member::Frontpage => Some(Stuff::News),
            Member::Pixel => Some(Stuff::Pixel),
            _ => None,
        }
    }
}

/// From one rule of the page to the next.
pub const RULE: f32 = 32.0;
/// The room the coil takes at the window's left edge.
pub const BINDING: f32 = 40.0;
/// How thick the pen line round a sheet is.
pub const PEN: f32 = 1.3;
/// Where the margin line stands in the sidebar.
const MARGIN: f32 = 9.0;

#[derive(Debug, Clone, Copy, PartialEq, Default)]
struct Sheet {
    stuff: Option<Stuff>,
    /// The coil or the frame.
    bound: bool,
    writing: Option<Writing>,
    pen: Pen,
    rows: RowSpace,
}

thread_local! {
    static SHEET: Cell<Sheet> = const {
        Cell::new(Sheet {
            stuff: None,
            bound: false,
            writing: None,
            pen: Pen::Own,
            rows: RowSpace::Normal,
        })
    };
}

/// Says what the window is drawn on. Asked before every change and every picture of it.
pub fn lay(settings: &Settings) {
    let stuff = Some(settings.theme)
        .filter(|theme| theme.is_lantern())
        .and_then(|theme| Member::of(theme).stuff());
    let own = settings.lantern.notebook;
    SHEET.set(Sheet {
        stuff,
        bound: match stuff {
            None | Some(Stuff::News | Stuff::Pixel) => false,
            Some(Stuff::Paper) => own.spiral,
            Some(Stuff::Slate | Stuff::Cork) => settings.lantern.frame,
        },
        writing: (stuff == Some(Stuff::Paper)).then_some(own.writing),
        pen: settings.lantern.pen,
        rows: settings.terminal_text.rows,
    });
    iced_wgpu::shape::replace(shape_of(stuff));
}

/// Runs `draw` as if the window were made of `stuff`, for a small picture of another theme.
pub(super) fn written_as<T>(stuff: Option<Stuff>, draw: impl FnOnce() -> T) -> T {
    let window = SHEET.replace(Sheet {
        stuff,
        ..Sheet::default()
    });
    let drawn = draw();
    SHEET.set(window);
    drawn
}

/// What the window is made of, on a theme that looks like a thing.
pub fn stuff() -> Option<Stuff> {
    SHEET.get().stuff
}

/// Whether titles and labels are handwritten.
pub fn on() -> bool {
    pen().is_some()
}

/// The pen the window is written with; none where it is printed.
pub(super) fn pen() -> Option<(Stuff, Pen)> {
    let sheet = SHEET.get();
    sheet
        .stuff
        .zip(Some(sheet.pen))
        .filter(|(_, pen)| *pen != Pen::Printed)
}

/// Whether this is Front page or Pixel; see [`Look::sharp`].
pub fn sharp() -> bool {
    matches!(stuff(), Some(Stuff::News | Stuff::Pixel))
}

/// How thick the line round what is chosen is.
pub(super) fn line_width() -> f32 {
    if stuff() == Some(Stuff::Pixel) {
        3.0
    } else {
        1.0
    }
}

fn ruled() -> bool {
    stuff() == Some(Stuff::Paper)
}

/// The room the coil or the frame takes at each side of the window.
pub fn insets() -> Padding {
    let sheet = SHEET.get();
    match sheet.stuff {
        Some(Stuff::Paper) if sheet.bound => Padding::ZERO.left(BINDING),
        Some(Stuff::Slate | Stuff::Cork) if sheet.bound => Padding::from(boards::FRAME),
        _ => Padding::ZERO,
    }
}

pub(super) fn handwritten() -> bool {
    SHEET.get().writing == Some(Writing::Hand)
}

fn lined() -> bool {
    matches!(SHEET.get().writing, Some(Writing::Lined | Writing::Hand))
}

/// The height of a terminal row whose text is `size` high.
pub fn terminal_row(size: f32) -> f32 {
    (size * SHEET.get().rows.height(lined())).round()
}

/// How much of its size a terminal cell is wide where the handwritten face is used.
pub fn terminal_advance() -> Option<f32> {
    handwritten().then_some(super::fonts::HAND_ADVANCE)
}

/// Everything that sets how many cells a terminal has; when it changes, terminals are measured again.
pub fn measure() -> (bool, bool, RowSpace) {
    (lined(), handwritten(), SHEET.get().rows)
}

/// The height a row of the sidebar's list takes on ruled lines, where it would take `own` with its `gap`.
pub fn list_row(own: f32, gap: f32) -> f32 {
    if ruled() {
        ((own + gap) / RULE).round().max(1.0) * RULE - gap
    } else {
        own
    }
}

/// `paper` on Notebook's ruled lines, `other` elsewhere.
pub fn or<T>(paper: T, other: T) -> T {
    if ruled() {
        paper
    } else {
        other
    }
}

/// The colours the page is ruled and bound with.
#[derive(Debug, Clone, Copy)]
struct Inks {
    rule: Color,
    margin: Color,
    hole: Color,
    coil: Color,
    shine: Color,
}

fn of(hex: u32) -> Color {
    let [_, r, g, b] = hex.to_be_bytes();
    Color::from_rgb8(r, g, b)
}

fn inks(light: bool) -> Inks {
    let [rule, margin, hole, coil, shine] = if light {
        [0xc9cfe2, 0xaeb6d2, 0xc3c8da, 0x23252f, 0x8f94a8]
    } else {
        [0x272b3d, 0x3d4468, 0x05060a, 0xa9adbd, 0xffffff]
    };
    Inks {
        rule: of(rule),
        margin: of(margin),
        hole: of(hole),
        coil: of(coil),
        shine: of(shine),
    }
}

impl Look {
    /// Whether sheets and buttons have a line drawn round them.
    pub fn paper(&self) -> bool {
        self.stuff.is_some()
    }

    /// The colour and width of the line round a card, a pane or a button.
    pub fn edge(&self) -> (Color, f32) {
        let width = match self.stuff {
            Some(Stuff::Paper) => PEN,
            Some(Stuff::Slate) => 1.6,
            Some(Stuff::Pixel) => 3.0,
            Some(Stuff::Cork | Stuff::News) | None => 1.0,
        };
        (self.outline.unwrap_or(self.line), width)
    }

    /// `radius` on all four corners; on Notebook each a little different, as a hand draws them.
    pub fn corners(&self, radius: f32) -> Radius {
        match self.stuff {
            Some(Stuff::Paper) => {}
            // A sheet has cut corners, a button on it round ones.
            Some(Stuff::Cork) if (R_CONTROL + 1.0..100.0).contains(&radius) => {
                return boards::SHEET.into();
            }
            _ => return radius.into(),
        }
        let [a, b, c, d] = if radius > 100.0 {
            [12.0, 10.0, 13.0, 10.0]
        } else {
            [0.83, 0.67, 0.89, 0.61].map(|share: f32| (radius * share).max(4.0))
        };
        Radius {
            top_left: a,
            top_right: b,
            bottom_right: c,
            bottom_left: d,
        }
    }

    /// [`Look::edge`] and [`Look::corners`] as a border.
    pub fn outlined(&self, radius: f32) -> Border {
        let (color, width) = self.edge();
        Border {
            color,
            width,
            radius: self.corners(radius),
        }
    }

    /// The quiet ring of a panel, which is the pen line on Notebook.
    pub fn ringed(&self, radius: f32) -> Border {
        match self.stuff {
            Some(Stuff::Paper | Stuff::Pixel | Stuff::News) => return self.panel_edge(radius),
            // The chalk line is drawn over it, and a pinned sheet has only its shadow.
            Some(Stuff::Slate | Stuff::Cork) => {
                return Border {
                    radius: self.corners(radius),
                    ..Border::default()
                };
            }
            None => {}
        }
        Border {
            color: self.ring,
            width: 1.0,
            radius: radius.into(),
        }
    }

    /// What lies under a pane or a panel: a pinned sheet's shadow on Cork board.
    pub fn pinned(&self) -> iced::Shadow {
        if self.stuff == Some(Stuff::Cork) {
            boards::sheet_shadow(self.light)
        } else {
            iced::Shadow::default()
        }
    }

    /// The ink of a section's title.
    pub fn title_ink(&self) -> Color {
        match self.stuff {
            // Pink chalk is kept for titles.
            Some(Stuff::Slate) if !self.light => of(0xffc3d4),
            Some(Stuff::Slate | Stuff::Cork) => self.needs_ink,
            _ => self.accent_ink,
        }
    }

    /// The edge of the chosen row in a side menu.
    pub fn chosen(&self) -> Border {
        match self.stuff {
            Some(Stuff::Paper) => self.outlined(R_PILL),
            // A note stuck on Cork board has corners.
            Some(Stuff::Cork) => Border {
                radius: 2.0.into(),
                ..Border::default()
            },
            _ => Border {
                radius: R_PILL.into(),
                ..Border::default()
            },
        }
    }

    /// The chosen row of a side menu: on Chalkboard `row` is hatched with chalk instead of filled.
    pub(super) fn marked_row<'a, M: 'a>(&self, row: Element<'a, M>, height: f32) -> Element<'a, M> {
        if self.stuff == Some(Stuff::Slate) {
            hatched(self, row, height)
        } else {
            row
        }
    }

    /// What fills that row.
    pub(super) fn marked_fill(&self, fill: Color) -> Color {
        if self.stuff == Some(Stuff::Slate) {
            Color::TRANSPARENT
        } else {
            fill
        }
    }

    /// This look without the seams between the window's regions, which are one page on Notebook.
    pub fn bare(&self) -> Look {
        Look {
            seam: if self.paper() {
                Color::TRANSPARENT
            } else {
                self.seam
            },
            ..*self
        }
    }

    /// The colour of bars, rings and ticks: the pen on Notebook, whose fill is a darker ink.
    pub fn bar_ink(&self) -> Color {
        match self.stuff {
            Some(Stuff::Paper | Stuff::Cork) => self.accent_ink,
            Some(Stuff::News | Stuff::Pixel) => self.good,
            _ => self.p.accent,
        }
    }
}

/// Where the rules of the window's page are.
#[derive(Debug, Clone, Copy, Default)]
pub struct Page {
    /// Where the page starts under the top bar.
    pub top: f32,
    /// How wide the sidebar is; nothing where a page has the window to itself.
    pub side: f32,
    /// Where the first row of the sidebar's list ends, and how far the list is scrolled.
    pub first: f32,
    /// Where that list starts, and how much room is under it.
    pub list: (f32, f32),
    pub scrolled: f32,
    /// Whether the page's words stand on the page itself, and not on terminals of their own.
    pub sheet: bool,
    /// How high the row of tabs over a single terminal is, and how much room the docked panel takes at the right.
    pub tabs: f32,
    pub panel: f32,
}

/// What lies behind a window: what it is made of, whether it is light, and the page on it; none for a small picture.
#[derive(Debug, Clone, Copy)]
pub(super) struct Ground {
    pub stuff: Stuff,
    pub light: bool,
    pub page: Option<Page>,
}

impl Ground {
    /// In layers of its own, as a picture lies over everything else of its layer. A layer is not cut where the one
    /// around it is, so what is scrolled out of `viewport` is cut here.
    pub fn draw(
        self,
        renderer: &mut Renderer,
        bounds: Rectangle,
        viewport: Rectangle,
        radius: f32,
    ) {
        let Some(seen) = bounds.intersection(&viewport) else {
            return;
        };
        if self.stuff == Stuff::Cork {
            renderer.with_layer(seen, |renderer| {
                lay_cork(renderer, bounds, self.light, radius);
            });
        }
        if self.stuff == Stuff::Pixel {
            renderer.with_layer(seen, |renderer| {
                printed::lay_dither(renderer, bounds, self.light);
            });
        }
        renderer.with_layer(seen, |renderer| self.paint(renderer, bounds));
    }

    fn paint(self, renderer: &mut Renderer, bounds: Rectangle) {
        match (self.stuff, self.page) {
            (Stuff::Paper, Some(page)) => rule_page(renderer, bounds, self.light, page),
            (Stuff::Paper, None) => rule_card(renderer, bounds, self.light),
            (Stuff::Cork, Some(page)) => pin_sheets(renderer, bounds, self.light, page),
            (Stuff::News, Some(page)) => printed::rule_parts(renderer, bounds, self.light, page),
            (Stuff::Pixel, Some(page)) => printed::fill_parts(renderer, bounds, self.light, page),
            (Stuff::Cork | Stuff::News | Stuff::Pixel, None) | (Stuff::Slate, _) => {}
        }
        if self.page.is_some() && matches!(self.stuff, Stuff::Slate | Stuff::Cork) {
            sunk(renderer, bounds);
        }
    }
}

fn stroke(renderer: &mut Renderer, bounds: Rectangle, color: Color) {
    renderer.fill_quad(
        Quad {
            bounds,
            ..Quad::default()
        },
        color,
    );
}

/// The heights of the rules between `top` and `bottom`, one of them ending at `at`.
fn rules(top: f32, bottom: f32, at: f32) -> impl Iterator<Item = f32> {
    let first = top + (at - top).rem_euclid(RULE);
    let count = ((bottom - first) / RULE).floor().max(0.0) as usize + 1;
    (0..count)
        .map(move |n| first + n as f32 * RULE - 1.0)
        .filter(move |y| *y > top && *y < bottom)
}

/// Rules `bounds`. The part under the sidebar moves with the sidebar's list.
fn rule_page(renderer: &mut Renderer, bounds: Rectangle, light: bool, page: Page) {
    let inks = inks(light);
    let bottom = bounds.y + bounds.height;
    let line = |x: f32, y: f32, width: f32| Rectangle {
        x,
        y,
        width: width.max(0.0),
        height: 1.0,
    };
    let at = bounds.y + page.first;
    // Words elsewhere do not stand on the rules, so those are only where the list's rows do.
    let (from, to) = (bounds.y + page.list.0, bottom - page.list.1);
    for y in rules(from, to, at - page.scrolled) {
        stroke(renderer, line(bounds.x, y, page.side), inks.rule);
    }
    if page.side > 0.0 && to > from {
        let margin = Rectangle {
            x: bounds.x + MARGIN,
            y: from,
            width: 1.0,
            height: (to - from).max(0.0),
        };
        stroke(renderer, margin, inks.margin);
    }
}

/// A small ruled page, for the picture of the theme in Settings.
fn rule_card(renderer: &mut Renderer, bounds: Rectangle, light: bool) {
    let inks = inks(light);
    let mut y = bounds.y + 20.0;
    while y < bounds.y + bounds.height - 8.0 {
        let line = Rectangle {
            x: bounds.x,
            y,
            width: bounds.width,
            height: 1.0,
        };
        stroke(renderer, line, inks.rule);
        y += 20.0;
    }
}

/// The colour of the rules under a terminal's rows, when it has them.
pub fn terminal_rule(look: &Look) -> Option<Color> {
    (look.stuff == Some(Stuff::Paper) && lined()).then(|| inks(look.light).rule)
}

/// Rules under the rows of a terminal, `row` high, from `from` down to the end of `within`.
pub(super) fn rule_rows(
    renderer: &mut Renderer,
    within: Rectangle,
    from: f32,
    row: f32,
    color: Color,
) {
    if row < 4.0 {
        return;
    }
    let mut y = from + row - 1.0;
    while y < within.y + within.height {
        if y >= within.y {
            let line = Rectangle {
                y,
                height: 1.0,
                ..within
            };
            stroke(renderer, line, color);
        }
        y += row;
    }
}

struct Coil {
    base: Color,
    inks: Inks,
    page: Page,
}

#[derive(Default)]
struct Drawn {
    cache: Cache,
    of: Cell<Option<([u8; 4], [u32; 4])>>,
}

/// The coil down the window's left edge, or an empty place that keeps the page beside it the same one.
pub fn coil<'a, M: 'a>(look: &Look, page: Page) -> Element<'a, M> {
    if look.stuff != Some(Stuff::Paper) || insets().left <= 0.0 {
        return Space::new().into();
    }
    Canvas::new(Coil {
        base: look.p.bg,
        inks: inks(look.light),
        page,
    })
    .width(Length::Fixed(BINDING))
    .height(Length::Fill)
    .into()
}

impl Coil {
    fn paint(&self, frame: &mut Frame, height: f32) {
        frame.fill_rectangle(Point::ORIGIN, frame.size(), self.base);
        let (from, under) = self.page.list;
        for y in rules(from, height - under, self.page.first - self.page.scrolled) {
            frame.fill_rectangle(
                Point::new(0.0, y),
                iced::Size::new(BINDING, 1.0),
                self.inks.rule,
            );
        }
        let wire = |color: Color, width: f32| {
            Stroke::default()
                .with_color(color)
                .with_width(width)
                .with_line_cap(LineCap::Round)
        };
        let mut y = 24.0;
        while y < height + 12.0 {
            let at = |x: f32, dy: f32| Point::new(x, y + dy);
            frame.fill(&Path::circle(at(31.0, 0.0), 5.5), self.inks.hole);
            let arc = Path::new(|p| {
                p.move_to(at(-4.0, -7.0));
                p.bezier_curve_to(at(14.0, -13.0), at(31.0, -11.0), at(31.0, -1.0));
            });
            frame.stroke(&arc, wire(self.inks.coil, 4.2));
            let light = Path::new(|p| {
                p.move_to(at(0.0, -9.0));
                p.bezier_curve_to(at(14.0, -13.0), at(27.0, -11.0), at(29.5, -5.0));
            });
            let shine = super::look::alpha(self.inks.shine, 70.0);
            frame.stroke(&light, wire(shine, 1.0));
            y += RULE;
        }
    }
}

impl<M> canvas::Program<M> for Coil {
    type State = Drawn;

    fn draw(
        &self,
        state: &Drawn,
        renderer: &Renderer,
        _theme: &Theme,
        bounds: Rectangle,
        _cursor: mouse::Cursor,
    ) -> Vec<canvas::Geometry> {
        let page = self.page;
        let places = [page.first, page.scrolled, page.list.0, page.list.1];
        let of = Some((self.base.into_rgba8(), places.map(f32::to_bits)));
        if state.of.replace(of) != of {
            state.cache.clear();
        }
        let drawn = state.cache.draw(renderer, bounds.size(), |frame| {
            self.paint(frame, bounds.height);
        });
        vec![drawn]
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::settings::Theme as Name;

    #[test]
    fn the_paper_goes_with_its_theme_and_its_choices() {
        let mut settings = Settings {
            theme: Name::Notebook,
            ..Settings::default()
        };
        lay(&settings);
        assert_eq!(insets().left, BINDING);
        assert_eq!(terminal_row(13.0), 19.0);
        settings.terminal_text.rows = RowSpace::Roomy;
        let before = measure();
        lay(&settings);
        assert_eq!(terminal_row(13.0), 24.0);
        assert_ne!(measure(), before, "terminals are measured again");
        settings.terminal_text.rows = RowSpace::Normal;
        lay(&settings);
        assert_eq!(list_row(52.0, 2.0), 62.0);
        assert_eq!(list_row(32.0, 2.0), 30.0);
        settings.lantern.notebook.spiral = false;
        settings.lantern.notebook.writing = Writing::Plain;
        lay(&settings);
        assert_eq!((insets().left, terminal_row(13.0)), (0.0, 17.0));
        settings.theme = Name::Crystal;
        settings.lantern.notebook = Default::default();
        lay(&settings);
        assert!(!on());
        assert_eq!((insets().left, terminal_row(13.0)), (0.0, 17.0));
        assert_eq!(list_row(52.0, 2.0), 52.0);
        settings.theme = Name::Corkboard;
        lay(&settings);
        assert!(on() && insets() == Padding::from(boards::FRAME));
        assert_eq!((terminal_row(13.0), list_row(52.0, 2.0)), (17.0, 52.0));
        settings.lantern.frame = false;
        lay(&settings);
        assert_eq!(insets(), Padding::ZERO);
    }

    #[test]
    fn a_rule_ends_where_the_first_row_does_however_far_the_list_is_scrolled() {
        let at = |scrolled: f32| rules(48.0, 400.0, 130.0 - scrolled).collect::<Vec<_>>();
        assert_eq!(&at(0.0)[..3], [65.0, 97.0, 129.0]);
        assert_eq!(at(32.0), at(0.0));
        assert!(at(500.0).iter().all(|y| (48.0..400.0).contains(y)));
    }
}
