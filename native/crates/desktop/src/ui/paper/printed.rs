//! What Front page and Pixel are made of besides their boxes: the rules between the parts of the window, the dither, the
//! bars, the ticks and the colours of the number tiles.

use super::shape::{BLOCK, HEADED, LEFT, STORY};
use super::{of, stroke, Page, Stuff};
use crate::ui::look::{alpha, Look};
use iced::advanced::image::{FilterMethod, Handle, Image, Renderer as _};
use iced::mouse;
use iced::widget::canvas::{self, Frame, Path};
use iced::widget::{container, stack, Canvas, Space};
use iced::{Background, Border, Color, Element, Length, Point, Rectangle, Renderer, Size, Theme};
use std::cell::RefCell;

/// How thick Pixel's lines are.
const LINE: f32 = 3.0;

impl Look {
    /// Whether this is Front page or Pixel, which have no round corner and mark what is chosen with a block.
    pub fn sharp(&self) -> bool {
        self.news() || self.pixel()
    }

    pub fn news(&self) -> bool {
        self.stuff == Some(Stuff::News)
    }

    pub fn pixel(&self) -> bool {
        self.stuff == Some(Stuff::Pixel)
    }

    /// The fill and the ink of the page that is open, a chosen menu row and a chosen tab.
    pub fn chosen_colors(&self) -> (Color, Color) {
        if self.sharp() {
            (self.p.accent, self.p.on_accent)
        } else {
            (self.accent_soft, self.accent_ink)
        }
    }

    /// The same for what is open inside a part of the page; `other` where a theme has no colours of its own for it.
    /// Pixel keeps its bright block for the page itself.
    pub fn open_colors(&self, other: (Color, Color)) -> (Color, Color) {
        match self.stuff {
            Some(Stuff::News) => (self.p.accent, self.p.on_accent),
            Some(Stuff::Pixel) => (self.wash(), self.p.text),
            _ => other,
        }
    }

    /// The line round what is open on Pixel.
    pub fn open_edge(&self) -> Color {
        if self.pixel() {
            self.edge().0
        } else {
            Color::TRANSPARENT
        }
    }

    pub(in crate::ui) fn wash(&self) -> Color {
        of(if self.light { 0xb4cb84 } else { 0x3a3470 })
    }

    /// Pixel's quiet line and the empty cells of its bars, and Front page's dotted lines.
    pub fn soft_line(&self) -> Color {
        of(match (self.stuff, self.light) {
            (Some(Stuff::News), true) => 0xa39b89,
            (Some(Stuff::News), false) => 0x6a6454,
            (_, true) => 0x8ea66a,
            (_, false) => 0x4a4384,
        })
    }

    /// The line round a card.
    pub fn card_edge(&self, radius: f32) -> Border {
        if self.news() {
            return self.lined(STORY);
        }
        self.outlined(radius)
    }

    /// The line round the docked panel.
    pub fn panel_edge(&self, radius: f32) -> Border {
        if self.news() {
            return self.lined(LEFT);
        }
        self.outlined(radius)
    }

    /// The line round a pane, `of` a colour.
    pub(in crate::ui) fn headed_edge(&self, color: Color) -> Border {
        Border {
            color,
            ..self.lined(HEADED)
        }
    }

    fn lined(&self, name: f32) -> Border {
        Border {
            color: self.edge().0,
            width: 1.0,
            radius: name.into(),
        }
    }

    /// The corners of the page's main button.
    pub fn block(&self, radius: f32) -> iced::border::Radius {
        if self.sharp() {
            BLOCK.into()
        } else {
            self.corners(radius)
        }
    }

    /// The corners of a solid tile, such as a project's icon.
    pub fn tile_corner(&self, radius: f32) -> iced::border::Radius {
        if self.pixel() {
            BLOCK.into()
        } else {
            radius.into()
        }
    }

    /// The ink of a chosen menu row.
    pub fn checked(&self) -> crate::ui::look::Ink {
        if self.sharp() {
            crate::ui::look::Ink::OnAccent
        } else {
            crate::ui::look::Ink::Accent
        }
    }

    /// The fill and the ink of the number tile at `at`.
    pub fn tile_colors(&self, at: usize) -> Option<(Color, Color)> {
        let row: [(u32, u32); 6] = match (self.stuff?, self.light) {
            (Stuff::News, true) => [
                (0x9c1f17, 0xfbf4ea),
                (0x1c4a86, 0xf2f6fb),
                (0x1c6239, 0xf1f8f2),
                (0x6b4b00, 0xfbf5e3),
                (0x6a2c6e, 0xf8eff8),
                (0x1b1916, 0xf0eadb),
            ],
            (Stuff::News, false) => [
                (0xf29486, 0x2b0d08),
                (0x93bdf0, 0x0a1e38),
                (0x93d3a4, 0x082412),
                (0xe8c66e, 0x2a1f00),
                (0xdcaae0, 0x2c0f2f),
                (0xece5d3, 0x181612),
            ],
            (Stuff::Pixel, true) => [
                (0x24532f, 0xeef5d3),
                (0x8c2f1b, 0xfbeedd),
                (0x27467a, 0xe8f0fb),
                (0x5e4700, 0xfff3cf),
                (0x5b3a7a, 0xf3e9fb),
                (0x16241a, 0xe6edc6),
            ],
            (Stuff::Pixel, false) => [
                (0xffd166, 0x2a1d00),
                (0x73c9ff, 0x062338),
                (0x7be0a3, 0x06281c),
                (0xc4b0ff, 0x1f1445),
                (0xff9f6b, 0x35140a),
                (0xf4eed9, 0x1b1832),
            ],
            _ => return None,
        };
        let (fill, ink) = row[at % row.len()];
        Some((of(fill), of(ink)))
    }

    /// This look for words on a block of the main colour.
    pub fn reversed(&self) -> Look {
        self.inked(self.p.on_accent)
    }

    /// This look with every word in `ink`.
    fn inked(&self, ink: Color) -> Look {
        let mut look = *self;
        look.p.text = ink;
        look.p.text2 = ink;
        look.p.text3 = ink;
        look.accent_ink = ink;
        look.hover = alpha(ink, 14.0);
        look.press = alpha(ink, 22.0);
        look
    }

    /// This look for the folded projects, which stand on a dark strip on the light side of Pixel.
    pub fn railed(&self) -> Look {
        if !(self.pixel() && self.light) {
            return *self;
        }
        let mut look = self.inked(of(0xdbe5b6));
        look.p.bg = of(RAIL_LIGHT);
        look.outline = Some(of(0xdbe5b6));
        look
    }
}

const RAIL_LIGHT: u32 = 0x16241a;
const RAIL_DARK: u32 = 0x131022;

/// The parts of Front page's window: rules, and nothing filled.
pub(super) fn rule_parts(renderer: &mut Renderer, b: Rectangle, light: bool, page: Page) {
    let ink = of(if light { 0x1b1916 } else { 0xece5d3 });
    let line = |x: f32, y: f32, width: f32, height: f32| Rectangle {
        x: b.x + x,
        y: b.y + y,
        width: width.max(0.0),
        height: height.max(0.0),
    };
    if page.top > 0.0 {
        stroke(renderer, line(0.0, page.top - 6.0, b.width, 3.0), ink);
        stroke(renderer, line(0.0, page.top - 1.0, b.width, 1.0), ink);
    }
    if page.side > 0.0 {
        let height = b.height - page.top;
        stroke(renderer, line(page.side - 1.0, page.top, 1.0, height), ink);
    }
}

/// The parts of Pixel's window: the bar, the projects and the row of tabs are plain, and what is left round the panes
/// is dithered.
pub(super) fn fill_parts(renderer: &mut Renderer, b: Rectangle, light: bool, page: Page) {
    let [desk, bar, line] = if light {
        [0xc3d19a, 0xdbe5b6, 0x16241a]
    } else {
        [0x1b1832, 0x262248, 0x8178c0]
    }
    .map(of);
    let place = |x: f32, y: f32, right: f32, bottom: f32| Rectangle {
        x,
        y,
        width: (right - x).max(0.0),
        height: (bottom - y).max(0.0),
    };
    let (right, bottom) = (b.x + b.width, b.y + b.height);
    let (main, top) = (b.x + page.side, b.y + page.top);
    if page.sheet {
        stroke(renderer, b, desk);
    } else {
        let end = top + crate::theme::GAP + page.tabs;
        let edge = right - page.panel;
        if page.tabs > 0.0 {
            stroke(renderer, place(main, top, edge, end), desk);
        }
    }
    if page.top > 0.0 {
        stroke(renderer, place(b.x, b.y, right, top), bar);
        stroke(renderer, place(b.x, top - LINE, right, top), line);
    }
    if page.side > 0.0 {
        let folded = page.side <= crate::theme::RAIL + 1.0;
        let fill = match (folded, light) {
            (true, true) => of(RAIL_LIGHT),
            (true, false) => of(RAIL_DARK),
            (false, _) => bar,
        };
        stroke(renderer, place(b.x, top, main, bottom), fill);
        stroke(renderer, place(main - LINE, top, main, bottom), line);
    }
}

/// The side of the square that is laid next to itself.
const TILE: u32 = 256;

thread_local! {
    static DITHER: RefCell<Option<(bool, Handle)>> = const { RefCell::new(None) };
}

fn dither(light: bool) -> Handle {
    DITHER.with_borrow_mut(|kept| {
        if let Some((_, handle)) = kept.as_ref().filter(|(have, _)| *have == light) {
            return handle.clone();
        }
        let (desk, dot) = if light {
            ([0xc3, 0xd1, 0x9a, 0xff], [0xb9, 0xc9, 0x8c, 0xff])
        } else {
            ([0x1b, 0x18, 0x32, 0xff], [0x21, 0x1e, 0x3c, 0xff])
        };
        let pixels: Vec<u8> = (0..TILE * TILE)
            .flat_map(|at| {
                let (x, y) = (at % TILE, at / TILE);
                if (x / 4 + y / 4) % 2 == 0 {
                    dot
                } else {
                    desk
                }
            })
            .collect();
        let handle = Handle::from_rgba(TILE, TILE, pixels);
        *kept = Some((light, handle.clone()));
        handle
    })
}

/// Pixel's dither over `bounds`.
pub(super) fn lay_dither(renderer: &mut Renderer, bounds: Rectangle, light: bool) {
    let handle = dither(light);
    let side = TILE as f32;
    let count = |length: f32| (length / side).ceil().max(0.0) as usize;
    let (across, down) = (count(bounds.width), count(bounds.height));
    for at in 0..across * down {
        let place = Rectangle {
            x: bounds.x + (at % across) as f32 * side,
            y: bounds.y + (at / across) as f32 * side,
            width: side,
            height: side,
        };
        let tile = Image::new(handle.clone()).filter_method(FilterMethod::Nearest);
        renderer.draw_image(tile, place, bounds);
    }
}

/// The header of a pane on a ground of its own, with a line under it.
pub fn pane_head<'a, M: 'a>(look: &Look, header: Element<'a, M>) -> Element<'a, M> {
    if !look.sharp() {
        return header;
    }
    let (fill, line, width) = if look.pixel() {
        (look.p.surface, look.edge().0, LINE)
    } else {
        (Color::TRANSPARENT, look.edge().0, 1.0)
    };
    let face = container(header).style(move |_| flat(fill));
    let rule = container(bar_of(line, width))
        .width(Length::Fill)
        .height(Length::Fill)
        .align_y(iced::alignment::Vertical::Bottom);
    stack![face, rule].into()
}

fn flat(color: Color) -> container::Style {
    container::Style {
        background: Some(Background::Color(color)),
        ..container::Style::default()
    }
}

fn bar_of<'a, M: 'a>(color: Color, height: f32) -> Element<'a, M> {
    container(Space::new().width(Length::Fill).height(height))
        .style(move |_| flat(color))
        .into()
}

/// The box before a step: ticked, or open.
pub fn tick<'a, M: 'a>(look: &Look, done: bool) -> Element<'a, M> {
    const SIDE: f32 = 16.0;
    let look = *look;
    let inside: Element<'a, M> = match (done, look.pixel()) {
        (false, _) => Space::new().into(),
        (true, true) => container(Space::new().width(6.0).height(6.0))
            .style(move |_| flat(look.p.accent))
            .into(),
        (true, false) => crate::ui::icon_sized(crate::ui::icons::CHECK, 12.0, look.p.on_accent),
    };
    let fill = if done && look.news() {
        look.p.accent
    } else {
        Color::TRANSPARENT
    };
    container(inside)
        .center_x(Length::Fixed(SIDE))
        .center_y(Length::Fixed(SIDE))
        .style(move |_| container::Style {
            border: Border {
                color: look.edge().0,
                width: if look.pixel() { 2.0 } else { 1.0 },
                radius: 0.0.into(),
            },
            ..flat(fill)
        })
        .into()
}

/// The dotted line between two rows on Front page; nothing elsewhere.
pub fn dotted<'a, M: 'a>(look: &Look) -> Element<'a, M> {
    if !look.news() {
        return Space::new().into();
    }
    Canvas::new(Dots(look.soft_line()))
        .width(Length::Fill)
        .height(1.0)
        .into()
}

struct Dots(Color);

impl<M> canvas::Program<M> for Dots {
    type State = ();

    fn draw(
        &self,
        _state: &(),
        renderer: &Renderer,
        _theme: &Theme,
        bounds: Rectangle,
        _cursor: mouse::Cursor,
    ) -> Vec<canvas::Geometry> {
        let mut frame = Frame::new(renderer, bounds.size());
        let mut x = 0.0;
        while x < bounds.width {
            frame.fill_rectangle(Point::new(x, 0.0), Size::new(1.0, 1.0), self.0);
            x += 3.0;
        }
        vec![frame.into_geometry()]
    }
}

/// Pixel's small arrow before what is chosen.
pub fn arrow<'a, M: 'a>(color: Color) -> Element<'a, M> {
    Canvas::new(Arrow(color)).width(ARROW).height(12.0).into()
}

/// How wide it is.
pub const ARROW: f32 = 9.0;

struct Arrow(Color);

impl<M> canvas::Program<M> for Arrow {
    type State = ();

    fn draw(
        &self,
        _state: &(),
        renderer: &Renderer,
        _theme: &Theme,
        bounds: Rectangle,
        _cursor: mouse::Cursor,
    ) -> Vec<canvas::Geometry> {
        let mut frame = Frame::new(renderer, bounds.size());
        for at in 0_u8..3 {
            let step = f32::from(at) * 2.0;
            let size = Size::new(3.0, 12.0 - 2.0 * step);
            let left = f32::from(at) * 3.0;
            frame.fill_rectangle(Point::new(left, step), size, self.0);
        }
        vec![frame.into_geometry()]
    }
}

/// How a bar is drawn on these two themes.
#[derive(Debug, Clone, Copy, PartialEq)]
pub enum Meter {
    /// Cells, the empty ones in this colour.
    Cells(Color),
    /// Solid as far as it is full, then dots of this colour over a rule of the second.
    Halftone(Color, Color),
}

pub fn meter(look: &Look) -> Option<Meter> {
    match look.stuff? {
        Stuff::Pixel => Some(Meter::Cells(look.soft_line())),
        Stuff::News => Some(Meter::Halftone(look.p.text3, look.edge().0)),
        _ => None,
    }
}

impl Meter {
    /// Draws a bar full by `part` (0 to 1) in `ink`.
    pub fn draw(self, frame: &mut Frame, size: Size, part: f32, ink: Color) {
        let end = (size.width * part.clamp(0.0, 1.0)).round();
        match self {
            Meter::Cells(empty) => cells(frame, size, end, ink, empty),
            Meter::Halftone(dots, rule) => halftone(frame, size, end, ink, (dots, rule)),
        }
    }
}

fn cells(frame: &mut Frame, size: Size, end: f32, ink: Color, empty: Color) {
    let (w, h) = (size.width, size.height);
    let (wide, gap) = if h >= 12.0 { (12.0, 3.0) } else { (8.0, 2.0) };
    // The last cell ends with the bar, so all are stretched a little.
    let count = ((w + gap) / (wide + gap)).round().max(1.0);
    let pitch = (w + gap) / count;
    for at in 0..count as usize {
        let x = (at as f32 * pitch).round();
        let to = ((at + 1) as f32 * pitch).round() - gap;
        let full = end.clamp(x, to);
        let cell = |frame: &mut Frame, from: f32, to: f32, color: Color| {
            if to > from {
                frame.fill_rectangle(Point::new(from, 0.0), Size::new(to - from, h), color);
            }
        };
        cell(frame, x, full, ink);
        cell(frame, full, to, empty);
    }
}

fn halftone(frame: &mut Frame, size: Size, end: f32, ink: Color, (dots, rule): (Color, Color)) {
    let (w, h) = (size.width, size.height);
    frame.fill_rectangle(Point::new(0.0, h - 1.0), Size::new(w, 1.0), rule);
    if end > 0.0 {
        let full = Size::new(end.max(2.0), h - 1.0);
        frame.fill_rectangle(Point::ORIGIN, full, ink);
    }
    let tint = Path::new(|path| {
        let mut y = h - 3.5;
        while y >= 0.0 {
            let mut x = end + 2.0;
            while x < w - 1.0 {
                path.rectangle(Point::new(x, y), Size::new(1.5, 1.5));
                x += 4.0;
            }
            y -= 3.0;
        }
    });
    frame.fill(&tint, dots);
}
