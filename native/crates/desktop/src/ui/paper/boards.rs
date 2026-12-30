//! What Chalkboard and Cork board are made of: the frame round the window, the cork with its sheets, pins and string,
//! the rough chalk line, the chalked row and the sticky notes.

use super::{of, stroke, Page, Stuff};
use crate::ui::look::{alpha, Ink, Look};
use crate::ui::tokens::{SP2, SP3};
use crate::ui::typo::Role;
use iced::advanced::image::{FilterMethod, Handle, Image, Renderer as _};
use iced::advanced::renderer::{Quad, Renderer as _};
use iced::gradient::Linear;
use iced::mouse;
use iced::widget::canvas::{self, Cache, Frame, LineCap, Path, Stroke};
use iced::widget::{column, container, Canvas};
use iced::{
    Background, Border, Color, Degrees, Element, Gradient, Length, Padding, Point, Rectangle,
    Renderer, Shadow, Size, Theme, Vector,
};
use std::cell::RefCell;

/// How thick the frame round a board is.
pub const FRAME: f32 = 12.0;
/// How thick a chalk line is.
pub(super) const CHALK: f32 = 2.4;
/// The side of the square of cork that is laid next to itself over the window.
const TILE: u32 = 512;
/// How round a pinned sheet's corners are.
pub(super) const SHEET: f32 = 3.0;
const PIN: f32 = 8.0;

/// `page` in the frame of its board, with `grip` over the frame's top: the place to move the window by. Without a
/// frame it is `page` alone in the same places, so that a change of theme keeps it.
pub fn mount<'a, M: 'a>(
    look: &Look,
    grip: Element<'a, M>,
    page: impl Into<Element<'a, M>>,
) -> Element<'a, M> {
    let edge = super::insets().right;
    let tones = match (look.stuff, look.light) {
        _ if edge <= 0.0 => None,
        (Some(Stuff::Slate), false) => Some([0xa8703f, 0x7d4d28, 0x93602f, 0x6b3f1f]),
        (Some(Stuff::Slate), true) => Some([0xdfe3e7, 0xaab1b8, 0xc9ced3, 0x8f979f]),
        (Some(Stuff::Cork), true) => Some([0x7a4e2c, 0x6d4526, 0x74492a, 0x5b381d]),
        (Some(Stuff::Cork), false) => Some([0x342012, 0x2b1a0d, 0x301e10, 0x211309]),
        _ => None,
    };
    let wood = tones.map(|tones| {
        let slant = Linear::new(Degrees(170.0));
        let stops = tones.into_iter().zip([0.0, 0.4, 0.6, 1.0]);
        stops.fold(slant, |slant, (tone, at)| slant.add_stop(at, of(tone)))
    });
    let grip = container(grip).height(edge).width(Length::Fill).clip(true);
    let sides = Padding {
        top: 0.0,
        ..Padding::from(edge)
    };
    container(column![grip, container(page).padding(sides)])
        .width(Length::Fill)
        .height(Length::Fill)
        .style(move |_| container::Style {
            background: wood.map(|wood| Background::Gradient(Gradient::Linear(wood))),
            ..container::Style::default()
        })
        .into()
}

/// A repeatable number from 0 to 1.
fn chance(seed: u32) -> f32 {
    let mut n = seed.wrapping_mul(0x9e37_79b1) ^ 0x5bd1_e995;
    n ^= n >> 15;
    n = n.wrapping_mul(0x2c1b_3c6d);
    n ^= n >> 12;
    n = n.wrapping_mul(0x297a_2d39);
    n ^= n >> 15;
    (n >> 8) as f32 / 16_777_216.0
}

/// A square of cork as RGBA bytes: its colour with darker and paler crumbs that go on over its edges.
fn cork(light: bool) -> Vec<u8> {
    let (base, dark, pale) = if light {
        (
            [200.0, 154.0, 98.0],
            [122.0, 79.0, 36.0],
            [238.0, 208.0, 160.0],
        )
    } else {
        ([74.0, 52.0, 32.0], [38.0, 24.0, 13.0], [112.0, 84.0, 54.0])
    };
    let side = TILE as usize;
    let mut field: Vec<[f32; 3]> = vec![base; side * side];
    let crumbs = TILE * TILE / 110;
    for n in 0..crumbs {
        let roll = |salt: u32| chance(n.wrapping_mul(7).wrapping_add(salt));
        let (cx, cy) = (roll(1) * TILE as f32, roll(2) * TILE as f32);
        let (rx, ry) = (0.8 + roll(3) * 2.2, 0.8 + roll(4) * 1.6);
        let tone = if roll(5) < 0.6 { dark } else { pale };
        let strength = 0.12 + roll(6) * 0.34;
        for dy in -4..=4_i32 {
            for dx in -4..=4_i32 {
                let (x, y) = (cx.floor() + dx as f32, cy.floor() + dy as f32);
                let far = ((x - cx) / rx).powi(2) + ((y - cy) / ry).powi(2);
                let part = strength * (1.0 - far).clamp(0.0, 1.0);
                if part <= 0.0 {
                    continue;
                }
                let wrap = |at: f32| at.rem_euclid(TILE as f32) as usize % side;
                let place = &mut field[wrap(y) * side + wrap(x)];
                *place = std::array::from_fn(|i| place[i] + (tone[i] - place[i]) * part);
            }
        }
    }
    let bytes = |color: [f32; 3]| {
        let [r, g, b] = color.map(|c| c.round().clamp(0.0, 255.0) as u8);
        [r, g, b, 255]
    };
    field.into_iter().flat_map(bytes).collect()
}

thread_local! {
    /// The cork last shown and whether it is the light one; made when it is first needed.
    static CORK: RefCell<Option<(bool, Handle)>> = const { RefCell::new(None) };
}

fn cork_tile(light: bool) -> Handle {
    CORK.with_borrow_mut(|kept| {
        if let Some((_, handle)) = kept.as_ref().filter(|(have, _)| *have == light) {
            return handle.clone();
        }
        let handle = Handle::from_rgba(TILE, TILE, cork(light));
        *kept = Some((light, handle.clone()));
        handle
    })
}

/// Cork over `bounds`, its corners rounded by `radius`.
pub(super) fn lay_cork(renderer: &mut Renderer, bounds: Rectangle, light: bool, radius: f32) {
    let handle = cork_tile(light);
    let side = TILE as f32;
    let (across, down) = (
        (bounds.width / side).ceil().max(0.0) as usize,
        (bounds.height / side).ceil().max(0.0) as usize,
    );
    for at in 0..across * down {
        let place = Rectangle {
            x: bounds.x + (at % across) as f32 * side,
            y: bounds.y + (at / across) as f32 * side,
            width: side,
            height: side,
        };
        let mut tile = Image::new(handle.clone()).filter_method(FilterMethod::Nearest);
        tile.border_radius = radius.into();
        renderer.draw_image(tile, place, bounds);
    }
}

/// The sheets of `page` pinned on the cork.
pub(super) fn pin_sheets(renderer: &mut Renderer, bounds: Rectangle, light: bool, page: Page) {
    let paper = of(if light { 0xfffdf7 } else { 0x2a2622 });
    let list = of(if light { 0xf6ecd8 } else { 0x302a23 });
    let colors = [paper, list, paper, paper];
    for (place, color) in sheets(bounds, page).into_iter().zip(colors) {
        if let Some(place) = place {
            pinned(renderer, place, color, light);
        }
    }
}

/// The sheets of a page on the cork: the top bar, the sidebar, the whole page where its words stand on it, and the
/// row of tabs over a single terminal.
fn sheets(bounds: Rectangle, page: Page) -> [Option<Rectangle>; 4] {
    let (right, bottom) = (bounds.x + bounds.width, bounds.y + bounds.height);
    let between = |x: f32, y: f32, to: f32, end: f32| Rectangle {
        x,
        y,
        width: (to - x).max(0.0),
        height: (end - y).max(0.0),
    };
    let top = bounds.y + page.top;
    let main = bounds.x + page.side + if page.side > 0.0 { 4.0 } else { 8.0 };
    let shown = |yes: bool, place: Rectangle| yes.then_some(place);
    [
        shown(
            page.top > 0.0,
            between(bounds.x + 8.0, bounds.y + 4.0, right - 8.0, top - 4.0),
        ),
        shown(
            page.side > 0.0,
            between(
                bounds.x + 4.0,
                top + 6.0,
                bounds.x + page.side - 2.0,
                bottom - 8.0,
            ),
        ),
        shown(
            page.sheet,
            between(main, top + 6.0, right - 8.0, bottom - 8.0),
        ),
        shown(
            page.tabs > 0.0 && !page.sheet,
            between(
                main + 4.0,
                top + 4.0,
                // It ends where the session under it does.
                right - page.panel - if page.panel > 0.0 { 16.0 } else { 8.0 },
                top + 8.0 + page.tabs,
            ),
        ),
    ]
}

/// How much of the board is seen under a page whose words stand on one sheet.
pub fn under(look: &Look, page: Page) -> f32 {
    if page.sheet && look.stuff == Some(super::Stuff::Cork) {
        8.0
    } else {
        0.0
    }
}

/// The shadow under a pinned sheet.
pub(super) fn sheet_shadow(light: bool) -> Shadow {
    Shadow {
        color: Color {
            a: if light { 0.38 } else { 0.6 },
            ..Color::BLACK
        },
        offset: Vector::new(0.0, 3.0),
        blur_radius: 10.0,
    }
}

fn pinned(renderer: &mut Renderer, bounds: Rectangle, color: Color, light: bool) {
    renderer.fill_quad(
        Quad {
            bounds,
            border: Border {
                radius: SHEET.into(),
                ..Border::default()
            },
            shadow: sheet_shadow(light),
            ..Quad::default()
        },
        color,
    );
}

/// What a canvas here was last drawn from, so that it is drawn again only when that changes.
struct Drawn<K> {
    cache: Cache,
    of: RefCell<Option<K>>,
}

impl<K> Default for Drawn<K> {
    fn default() -> Self {
        Drawn {
            cache: Cache::default(),
            of: RefCell::new(None),
        }
    }
}

impl<K: PartialEq + Clone> Drawn<K> {
    fn show(
        &self,
        key: &K,
        renderer: &Renderer,
        size: Size,
        paint: impl FnOnce(&mut Frame),
    ) -> Vec<canvas::Geometry> {
        if self.of.borrow().as_ref() != Some(key) {
            self.cache.clear();
            self.of.replace(Some(key.clone()));
        }
        vec![self.cache.draw(renderer, size, paint)]
    }
}

fn drawn_with(color: Color, width: f32) -> Stroke<'static> {
    Stroke::default()
        .with_color(color)
        .with_width(width)
        .with_line_cap(LineCap::Round)
}

/// The points of a rounded rectangle walked in even steps, each moved a little to one side.
fn wobbly(size: Size, inset: f32, round: [f32; 4], seed: u32) -> Vec<Point> {
    const STEP: f32 = 7.0;
    let (w, h) = (size.width - 2.0 * inset, size.height - 2.0 * inset);
    let [a, b, c, d] = round;
    // Each side, which way it goes, and the corner at its end.
    let sides = [
        (w - a - b, 0.0_f32, b),
        (h - b - c, 90.0, c),
        (w - c - d, 180.0, d),
        (h - d - a, 270.0, a),
    ];
    if sides.iter().any(|(length, ..)| *length < 0.0) {
        return Vec::new();
    }
    let mut points = Vec::new();
    let mut at = Point::new(inset + a, inset);
    for (length, turn, radius) in sides {
        let (sin, cos) = turn.to_radians().sin_cos();
        let steps = (length / STEP).ceil().max(1.0) as usize;
        for n in 0..steps {
            let along = length * n as f32 / steps as f32;
            points.push(Point::new(at.x + cos * along, at.y + sin * along));
        }
        at = Point::new(at.x + cos * length, at.y + sin * length);
        // The corner turns to the right round a point beside the line's end.
        let middle = Point::new(at.x - sin * radius, at.y + cos * radius);
        if radius <= 0.0 {
            points.push(at);
            continue;
        }
        let bend = radius * std::f32::consts::FRAC_PI_2;
        let steps = (bend / STEP).ceil().max(2.0) as usize;
        for n in 0..=steps {
            let angle = (turn - 90.0 + 90.0 * n as f32 / steps as f32).to_radians();
            at = Point::new(
                middle.x + radius * angle.cos(),
                middle.y + radius * angle.sin(),
            );
            points.push(at);
        }
    }
    let nudge = |n: usize, salt: u32| (chance(seed ^ (n as u32 * 2 + salt)) - 0.5) * 1.7;
    points
        .into_iter()
        .enumerate()
        .map(|(n, point)| Point::new(point.x + nudge(n, 0), point.y + nudge(n, 1)))
        .collect()
}

#[derive(Debug, Clone, Copy, PartialEq)]
struct Rough {
    color: [u8; 4],
    round: [f32; 4],
}

impl<M> canvas::Program<M> for Rough {
    type State = Drawn<(Rough, Size)>;

    fn draw(
        &self,
        state: &Self::State,
        renderer: &Renderer,
        _theme: &Theme,
        bounds: Rectangle,
        _cursor: mouse::Cursor,
    ) -> Vec<canvas::Geometry> {
        let size = bounds.size();
        state.show(&(*self, size), renderer, size, |frame| {
            let [r, g, b, a] = self.color;
            let color = Color::from_rgba8(r, g, b, f32::from(a) / 255.0);
            // Two passes of the chalk that do not lie quite on each other.
            for (seed, width, strength) in PASSES {
                let points = wobbly(size, CHALK, self.round, seed);
                let Some((first, rest)) = points.split_first() else {
                    return;
                };
                let line = Path::new(|p| {
                    p.move_to(*first);
                    rest.iter().for_each(|point| p.line_to(*point));
                    p.close();
                });
                frame.stroke(&line, drawn_with(alpha(color, strength), width));
            }
        })
    }
}

/// The seed, the width and the strength of the two passes a chalk line is drawn in.
const PASSES: [(u32, f32, f32); 2] = [(11, CHALK, 78.0), (47, CHALK * 0.5, 60.0)];

/// The chalk line round a tab that is open to what is under it.
pub(super) fn chalk_tab(frame: &mut Frame, size: Size, radius: f32, color: Color) {
    let whole = Size::new(size.width, size.height + 40.0);
    for (seed, width, strength) in PASSES {
        let points = wobbly(whole, CHALK, [radius, radius, 0.0, 0.0], seed);
        // The line starts at the top and ends there: what is left of its end goes up the left side.
        let low = |point: &Point| point.y > size.height;
        let down = points.iter().position(low).unwrap_or(points.len());
        let up = points.iter().rposition(low).map_or(0, |at| at + 1);
        let mut line = points[up..].iter().chain(&points[..down]);
        let Some(first) = line.next() else {
            continue;
        };
        let path = Path::new(|p| {
            p.move_to(*first);
            line.for_each(|point| p.line_to(*point));
        });
        frame.stroke(&path, drawn_with(alpha(color, strength), width));
    }
}

/// `content` with a chalk line in `color` round it, on Chalkboard; `content` elsewhere.
pub fn chalked<'a, M: 'a>(
    look: &Look,
    content: Element<'a, M>,
    color: Color,
    corners: impl Into<iced::border::Radius>,
) -> Element<'a, M> {
    if look.stuff != Some(Stuff::Slate) {
        return content;
    }
    let line = Canvas::new(Rough {
        color: color.into_rgba8(),
        round: corners.into().into(),
    })
    .width(Length::Fill)
    .height(Length::Fill);
    iced::widget::stack![content, line].into()
}

#[derive(Debug, Clone, Copy, PartialEq)]
struct Hatched {
    color: [u8; 4],
}

impl<M> canvas::Program<M> for Hatched {
    type State = Drawn<(Hatched, Size)>;

    fn draw(
        &self,
        state: &Self::State,
        renderer: &Renderer,
        _theme: &Theme,
        bounds: Rectangle,
        _cursor: mouse::Cursor,
    ) -> Vec<canvas::Geometry> {
        const STEP: f32 = 7.0;
        let size = bounds.size();
        state.show(&(*self, size), renderer, size, |frame| {
            let [r, g, b, _] = self.color;
            let color = Color::from_rgb8(r, g, b);
            let corner = Path::rounded_rectangle(Point::ORIGIN, size, 9.0.into());
            frame.fill(&corner, alpha(color, 7.0));
            let lean = size.height * 0.53;
            let mut x = 5.0;
            let (low, right) = (size.height - 3.0, size.width - 5.0);
            // The last strokes end at the row's side instead of its top.
            while x < right {
                let part = ((right - x) / lean).min(1.0);
                let end = Point::new(x + lean * part, low - (low - 3.0) * part);
                let line = Path::line(Point::new(x, low), end);
                frame.stroke(&line, drawn_with(alpha(color, 9.0), 3.0));
                x += STEP;
            }
        })
    }
}

/// The chosen row of a list on Chalkboard: `content` over slanted strokes of chalk.
pub fn hatched<'a, M: 'a>(look: &Look, content: Element<'a, M>, height: f32) -> Element<'a, M> {
    let color = if look.light {
        look.p.accent
    } else {
        look.p.text
    };
    let strokes = Canvas::new(Hatched {
        color: color.into_rgba8(),
    })
    .width(Length::Fill)
    .height(height);
    iced::widget::stack![strokes, content].into()
}

/// A pin, by the middle of its head: a blue one or a red one.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct Pin {
    pub at: Point,
    pub blue: bool,
}

#[derive(Debug, Clone, PartialEq)]
struct Pins {
    pins: Vec<Pin>,
    string: Option<(Point, Point)>,
}

impl<M> canvas::Program<M> for Pins {
    type State = Drawn<Pins>;

    fn draw(
        &self,
        state: &Self::State,
        renderer: &Renderer,
        _theme: &Theme,
        bounds: Rectangle,
        _cursor: mouse::Cursor,
    ) -> Vec<canvas::Geometry> {
        state.show(self, renderer, bounds.size(), |frame| {
            let shade = |strength: f32| Color {
                a: strength,
                ..Color::BLACK
            };
            for pin in &self.pins {
                let under = Point::new(pin.at.x + 1.5, pin.at.y + 3.5);
                frame.fill(&Path::circle(under, PIN), shade(0.22));
            }
            if let Some((from, to)) = self.string {
                let hang = |down: f32| {
                    let middle = Point::new(from.x.midpoint(to.x), from.y.max(to.y) + 5.0 + down);
                    Path::new(|p| {
                        p.move_to(Point::new(from.x, from.y + down));
                        p.quadratic_curve_to(middle, Point::new(to.x, to.y + down));
                    })
                };
                frame.stroke(&hang(3.0), drawn_with(shade(0.2), 2.6));
                frame.stroke(&hang(0.0), drawn_with(of(0xc4170c), 2.4));
            }
            for pin in &self.pins {
                let tones = if pin.blue {
                    [0x0d3d73, 0x1c67b8, 0xa9d3ff]
                } else {
                    [0x8f150b, 0xd4291b, 0xff9d8f]
                };
                let shapes = [(0.0, PIN), (-0.8, PIN - 1.6), (-2.6, 2.4)];
                for (tone, (off, radius)) in tones.into_iter().zip(shapes) {
                    let at = Point::new(pin.at.x + off, pin.at.y + off);
                    frame.fill(&Path::circle(at, radius), of(tone));
                }
            }
        })
    }
}

/// Pins over the page, and the red string between two places. It takes no presses.
pub fn pins<'a, M: 'a>(pins: Vec<Pin>, string: Option<(Point, Point)>) -> Element<'a, M> {
    Canvas::new(Pins { pins, string })
        .width(Length::Fill)
        .height(Length::Fill)
        .into()
}

/// `content` on a sticky note; each has the colour of its place in the list.
pub fn note<'a, M: 'a>(
    look: &Look,
    place: usize,
    content: impl Into<Element<'a, M>>,
) -> Element<'a, M> {
    let tones = if look.light {
        [0xfff0a8, 0xffd7dd, 0xcfeecb]
    } else {
        [0x57491c, 0x5b323b, 0x2c4d33]
    };
    let fill = of(tones[place % tones.len()]);
    container(content)
        .width(Length::Fill)
        .padding([SP3, SP2])
        .style(move |_| container::Style {
            background: Some(Background::Color(fill)),
            border: Border {
                radius: 2.0.into(),
                ..Border::default()
            },
            shadow: Shadow {
                color: Color {
                    a: 0.28,
                    ..Color::BLACK
                },
                offset: Vector::new(0.0, 2.0),
                blur_radius: 4.0,
            },
            ..container::Style::default()
        })
        .into()
}

/// `label` struck through, for a finished task on Chalkboard.
pub fn struck<'a, M: 'a>(look: &Look, role: Role, ink: Ink, label: String) -> Element<'a, M> {
    let (size, line, font) = role.metrics();
    let words = iced::widget::span(label)
        .color(look.ink(ink))
        .strikethrough(true);
    let words: iced::widget::text::Rich<'a, (), M> = iced::widget::rich_text![words];
    words
        .size(size)
        .line_height(iced::Pixels(line))
        .font(font)
        .width(Length::Fill)
        .into()
}

/// A thin line of the page's own frame, where the board meets the wood.
pub(super) fn sunk(renderer: &mut Renderer, bounds: Rectangle) {
    if super::insets().right <= 0.0 {
        return;
    }
    for (depth, strength) in [(1.0, 0.30), (2.0, 0.16), (3.0, 0.08)] {
        let dark = Color {
            a: strength,
            ..Color::BLACK
        };
        let top = Rectangle {
            y: bounds.y + depth - 1.0,
            height: 1.0,
            ..bounds
        };
        let left = Rectangle {
            x: bounds.x + depth - 1.0,
            width: 1.0,
            ..bounds
        };
        stroke(renderer, top, dark);
        stroke(renderer, left, dark);
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_chalk_line_stays_in_its_place_and_closes() {
        let size = Size::new(420.0, 260.0);
        let points = wobbly(size, CHALK, [12.0, 0.0, 12.0, 12.0], 11);
        assert!(points.len() > 150);
        for point in &points {
            assert!((0.0..=size.width).contains(&point.x), "{point:?}");
            assert!((0.0..=size.height).contains(&point.y), "{point:?}");
        }
        let gaps = points.windows(2).map(|pair| pair[0].distance(pair[1]));
        assert!(gaps.fold(0.0, f32::max) < 10.0);
        assert!(points[0].distance(points[points.len() - 1]) < 4.0);
        assert!(wobbly(Size::new(10.0, 10.0), CHALK, [12.0; 4], 11).is_empty());
    }

    #[test]
    fn words_never_stand_on_bare_cork() {
        let bounds = Rectangle::with_size(Size::new(1400.0, 900.0));
        let page = Page {
            top: 48.0,
            side: 248.0,
            sheet: true,
            ..Page::default()
        };
        let [bar, list, main, tabs] = sheets(bounds, page);
        assert!(bar.is_some() && list.is_some() && tabs.is_none());
        assert!(main.is_some_and(|main| main.width > 1100.0 && main.height > 800.0));
        let [_, _, main, tabs] = sheets(
            bounds,
            Page {
                sheet: false,
                tabs: 36.0,
                panel: 380.0,
                ..page
            },
        );
        assert!(main.is_none());
        assert!(tabs.is_some_and(|tabs| tabs.x + tabs.width < 1021.0));
    }
}
