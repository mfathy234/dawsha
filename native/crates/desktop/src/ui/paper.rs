//! Notebook's paper: the rules and margin line of the page, the coil down its edge, the pen line round its sheets and
//! the lined terminal. What is on is set once for each picture of the window, so text roles can ask without a look.

use super::look::Look;
use crate::settings::Settings;
use crate::theme::lantern::{Member, Writing};
use iced::advanced::renderer::{Quad, Renderer as _};
use iced::border::Radius;
use iced::mouse;
use iced::widget::canvas::{self, Cache, Frame, LineCap, Path, Stroke};
use iced::widget::{Canvas, Space};
use iced::{Border, Color, Element, Length, Point, Rectangle, Renderer, Theme};
use std::cell::Cell;

/// From one rule of the page to the next.
pub const RULE: f32 = 32.0;
/// The room the coil takes at the window's left edge.
pub const BINDING: f32 = 40.0;
/// How thick the pen line round a sheet is.
pub const PEN: f32 = 1.3;
/// Where the margin line stands in the sidebar.
const MARGIN: f32 = 9.0;
/// A lined terminal row's height against its text size.
const ROW: f32 = 1.85;

#[derive(Debug, Clone, Copy, PartialEq, Default)]
struct Sheet {
    on: bool,
    spiral: bool,
    writing: Option<Writing>,
}

thread_local! {
    static SHEET: Cell<Sheet> = const {
        Cell::new(Sheet { on: false, spiral: false, writing: None })
    };
}

/// Says what the window is drawn on. Asked before every change and every picture of it.
pub fn lay(settings: &Settings) {
    let on = settings.theme.is_lantern() && Member::of(settings.theme) == Member::Notebook;
    let own = settings.lantern.notebook;
    SHEET.set(Sheet {
        on,
        spiral: on && own.spiral,
        writing: on.then_some(own.writing),
    });
}

/// Whether the window is drawn on paper.
pub fn on() -> bool {
    SHEET.get().on
}

/// The room the coil takes, or nothing.
pub fn binding() -> f32 {
    if SHEET.get().spiral {
        BINDING
    } else {
        0.0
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
    (size * if lined() { ROW } else { 1.3 }).round()
}

/// How much of its size a terminal cell is wide where the handwritten face is used.
pub fn terminal_advance() -> Option<f32> {
    handwritten().then_some(super::fonts::HAND_ADVANCE)
}

/// Everything that sets how many cells a terminal has; when it changes, terminals are measured again.
pub fn measure() -> (bool, bool, bool) {
    let sheet = SHEET.get();
    (sheet.spiral, lined(), handwritten())
}

/// The height a row of the sidebar's list takes on ruled lines, where it would take `own` with its `gap`.
pub fn list_row(own: f32, gap: f32) -> f32 {
    if on() {
        ((own + gap) / RULE).round().max(1.0) * RULE - gap
    } else {
        own
    }
}

/// `paper` on Notebook, `other` elsewhere.
pub fn or<T>(paper: T, other: T) -> T {
    if on() {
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

fn inks(light: bool) -> Inks {
    let of = |hex: u32| {
        let [_, r, g, b] = hex.to_be_bytes();
        Color::from_rgb8(r, g, b)
    };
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
    /// Whether this look is Notebook's.
    pub fn paper(&self) -> bool {
        self.outline.is_some()
    }

    /// The colour and width of the line round a card, a pane or a button.
    pub fn edge(&self) -> (Color, f32) {
        self.outline.map_or((self.line, 1.0), |pen| (pen, PEN))
    }

    /// `radius` on all four corners; on Notebook each a little different, as a hand draws them.
    pub fn corners(&self, radius: f32) -> Radius {
        if !self.paper() {
            return radius.into();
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
        if self.paper() {
            return self.outlined(radius);
        }
        Border {
            color: self.ring,
            width: 1.0,
            radius: radius.into(),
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
        if self.paper() {
            self.accent_ink
        } else {
            self.p.accent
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
    pub scrolled: f32,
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
pub(super) fn rule_page(renderer: &mut Renderer, bounds: Rectangle, light: bool, page: Page) {
    let inks = inks(light);
    let (top, bottom) = (bounds.y + page.top, bounds.y + bounds.height);
    let line = |x: f32, y: f32, width: f32| Rectangle {
        x,
        y,
        width: width.max(0.0),
        height: 1.0,
    };
    let at = bounds.y + page.first;
    for y in rules(top, bottom, at - page.scrolled) {
        stroke(renderer, line(bounds.x, y, page.side), inks.rule);
    }
    let right = bounds.x + page.side;
    for y in rules(top, bottom, at) {
        stroke(
            renderer,
            line(right, y, bounds.width - page.side),
            inks.rule,
        );
    }
    if page.side > 0.0 {
        let margin = Rectangle {
            x: bounds.x + MARGIN,
            y: top,
            width: 1.0,
            height: (bottom - top).max(0.0),
        };
        stroke(renderer, margin, inks.margin);
    }
}

/// A small ruled page, for the picture of the theme in Settings.
pub(super) fn rule_card(renderer: &mut Renderer, bounds: Rectangle, light: bool) {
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
    (look.paper() && lined()).then(|| inks(look.light).rule)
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
    of: Cell<Option<([u8; 4], u32)>>,
}

/// The coil down the window's left edge, or an empty place that keeps the page beside it the same one.
pub fn coil<'a, M: 'a>(look: &Look, page: Page) -> Element<'a, M> {
    if !look.paper() || binding() <= 0.0 {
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
        for y in rules(self.page.top, height, self.page.first) {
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
        let of = Some((self.base.into_rgba8(), self.page.first.to_bits()));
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
        assert_eq!(binding(), BINDING);
        assert_eq!(terminal_row(13.0), 24.0);
        assert_eq!(list_row(52.0, 2.0), 62.0);
        assert_eq!(list_row(32.0, 2.0), 30.0);
        settings.lantern.notebook.spiral = false;
        settings.lantern.notebook.writing = Writing::Plain;
        lay(&settings);
        assert_eq!((binding(), terminal_row(13.0)), (0.0, 17.0));
        settings.theme = Name::Crystal;
        settings.lantern.notebook = Default::default();
        lay(&settings);
        assert!(!on());
        assert_eq!((binding(), terminal_row(13.0)), (0.0, 17.0));
        assert_eq!(list_row(52.0, 2.0), 52.0);
    }

    #[test]
    fn a_rule_ends_where_the_first_row_does_however_far_the_list_is_scrolled() {
        let at = |scrolled: f32| rules(48.0, 400.0, 130.0 - scrolled).collect::<Vec<_>>();
        assert_eq!(&at(0.0)[..3], [65.0, 97.0, 129.0]);
        assert_eq!(at(32.0), at(0.0));
        assert!(at(500.0).iter().all(|y| (48.0..400.0).contains(y)));
    }
}
