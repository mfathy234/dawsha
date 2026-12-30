//! The open session tab: one line runs round the tab and the session under it, in pen, in chalk or as a quiet ring.

use super::boards::{chalk_tab, CHALK};
use super::{Stuff, PEN};
use crate::ui::look::Look;
use iced::mouse;
use iced::widget::canvas::{self, Cache, Frame, Path, Stroke};
use iced::widget::{container, Canvas, Space};
use iced::{Color, Element, Length, Padding, Point, Rectangle, Renderer, Size, Theme};
use std::cell::Cell;

/// Where the open tab is.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct OpenTab {
    /// How far from the left end of the row it starts, and how wide it is.
    pub left: f32,
    pub width: f32,
    /// How high the row is.
    pub height: f32,
    pub radius: f32,
    /// The ground of the session under it, and the ink of the line round that.
    pub ground: Color,
    pub ink: Color,
}

struct Line {
    tab: OpenTab,
    chalk: bool,
    /// Whether it goes round the corners in steps.
    steps: bool,
    pen: f32,
}

#[derive(Default)]
struct Drawn {
    cache: Cache,
    of: Cell<Option<OpenTab>>,
}

/// How far the picture of the line reaches over the session, to open the session's own line there.
fn over(chalk: bool, pen: f32) -> f32 {
    if chalk {
        CHALK * 3.0
    } else {
        pen.ceil()
    }
}

/// The line round the open tab, over the row of tabs and the top of the session; nothing on Cork board, whose open tab is a
/// note.
pub fn open_tab<'a, M: 'a>(look: &Look, tab: OpenTab) -> Element<'a, M> {
    let (chalk, pen) = match look.stuff {
        Some(Stuff::Paper) => (false, PEN),
        Some(Stuff::Slate) => (true, PEN),
        // Those tabs are a note and a block of ink.
        Some(Stuff::Cork | Stuff::News) => return Space::new().into(),
        Some(Stuff::Pixel) => (false, 3.0),
        None => (false, 1.0),
    };
    let steps = look.pixel();
    let line = Canvas::new(Line {
        tab,
        chalk,
        steps,
        pen,
    })
    .width(Length::Fixed(tab.width))
    .height(Length::Fixed(tab.height + over(chalk, pen)));
    container(line).padding(Padding::ZERO.left(tab.left)).into()
}

impl Line {
    fn paint(&self, frame: &mut Frame) {
        let OpenTab {
            width,
            height,
            radius,
            ground,
            ink,
            ..
        } = self.tab;
        let edge = if self.chalk { CHALK * 1.6 } else { self.pen };
        let gap = Size::new(width - 2.0 * edge, over(self.chalk, self.pen));
        frame.fill_rectangle(Point::new(edge, height), gap, ground);
        if self.chalk {
            return chalk_tab(frame, Size::new(width, height + CHALK), radius, ink);
        }
        if self.steps {
            let mut fill = |x: f32, y: f32, w: f32, h: f32| {
                frame.fill_rectangle(Point::new(x, y), Size::new(w, h), ink);
            };
            let pen = self.pen;
            fill(pen, 0.0, width - 2.0 * pen, pen);
            fill(0.0, pen, pen, height);
            fill(width - pen, pen, pen, height);
            return;
        }
        let (near, far, top) = (self.pen / 2.0, width - self.pen / 2.0, self.pen / 2.0);
        let path = Path::new(|p| {
            p.move_to(Point::new(near, height + self.pen));
            p.line_to(Point::new(near, top + radius));
            p.arc_to(
                Point::new(near, top),
                Point::new(near + radius, top),
                radius,
            );
            p.line_to(Point::new(far - radius, top));
            p.arc_to(Point::new(far, top), Point::new(far, top + radius), radius);
            p.line_to(Point::new(far, height + self.pen));
        });
        let pen = Stroke::default().with_color(ink).with_width(self.pen);
        frame.stroke(&path, pen);
    }
}

impl<M> canvas::Program<M> for Line {
    type State = Drawn;

    fn draw(
        &self,
        state: &Drawn,
        renderer: &Renderer,
        _theme: &Theme,
        bounds: Rectangle,
        _cursor: mouse::Cursor,
    ) -> Vec<canvas::Geometry> {
        if state.of.replace(Some(self.tab)) != Some(self.tab) {
            state.cache.clear();
        }
        vec![state
            .cache
            .draw(renderer, bounds.size(), |frame| self.paint(frame))]
    }
}
