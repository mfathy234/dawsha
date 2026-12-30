//! One mark of the sheet as canvas geometry.

use super::editor::View;
use super::model::{Mark, Pt, Shape, WORDS_SIZE};
use super::stroke::{self, Seg};
use super::svg::Colors;
use iced::widget::canvas::{self, Frame, LineCap, LineJoin, Path, Stroke};
use iced::widget::text::{LineHeight, Shaping};
use iced::{alignment, Color, Pixels, Point, Size};

fn pen_stroke(mark: &Mark, colors: &Colors, view: View) -> Stroke<'static> {
    Stroke {
        line_cap: LineCap::Round,
        line_join: LineJoin::Round,
        ..Stroke::default()
            .with_color(colors.get(mark.c))
            .with_width(mark.w.width() * view.scale)
    }
}

pub(super) fn pen(frame: &mut Frame, points: &[Pt], mark: &Mark, colors: &Colors, view: View) {
    let Some(first) = points.first() else {
        return;
    };
    if points.len() == 1 {
        let dot = Path::circle(view.screen(*first), mark.w.width() * view.scale / 2.0);
        frame.fill(&dot, colors.get(mark.c));
        return;
    }
    let path = Path::new(|path| {
        path.move_to(view.screen(*first));
        for seg in stroke::smooth(points) {
            match seg {
                Seg::Quad { control, end } => {
                    path.quadratic_curve_to(view.screen(control), view.screen(end));
                }
                Seg::Line { end } => path.line_to(view.screen(end)),
            }
        }
    });
    frame.stroke(&path, pen_stroke(mark, colors, view));
}

pub(super) fn paint(frame: &mut Frame, mark: &Mark, colors: &Colors, view: View) {
    let path = match &mark.shape {
        Shape::Stroke { p } => return pen(frame, p, mark, colors, view),
        Shape::Words { at, s } => return words(frame, *at, s, colors.get(mark.c), view),
        Shape::Line { a, b } => Path::line(view.screen(*a), view.screen(*b)),
        Shape::Arrow { a, b } => Path::new(|path| {
            path.move_to(view.screen(*a));
            path.line_to(view.screen(*b));
            for barb in stroke::barbs(*a, *b, mark.w.width()) {
                path.move_to(view.screen(*b));
                path.line_to(view.screen(barb));
            }
        }),
        Shape::Box { a, b } => {
            let from = view.screen([a[0].min(b[0]), a[1].min(b[1])]);
            let to = view.screen([a[0].max(b[0]), a[1].max(b[1])]);
            let size = Size::new(to.x - from.x, to.y - from.y);
            let round = (4.0 * view.scale)
                .min(size.width / 2.0)
                .min(size.height / 2.0);
            Path::rounded_rectangle(from, size, round.into())
        }
    };
    frame.stroke(&path, pen_stroke(mark, colors, view));
}

fn words(frame: &mut Frame, at: Pt, text: &str, color: Color, view: View) {
    let size = WORDS_SIZE * view.scale;
    let start = view.screen(at);
    frame.fill_text(canvas::Text {
        content: text.to_string(),
        position: Point::new(start.x, start.y - size * 0.35),
        color,
        size: Pixels(size),
        line_height: LineHeight::Relative(1.3),
        font: crate::ui::typo::font_for(text, crate::ui::fonts::printed_medium()),
        align_y: alignment::Vertical::Center,
        shaping: Shaping::Advanced,
        ..canvas::Text::default()
    });
}
