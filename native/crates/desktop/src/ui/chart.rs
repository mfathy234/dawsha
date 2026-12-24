//! A resource graph: four dashed rules, a fading area under the line and a dot on the newest sample.

use iced::mouse;
use iced::widget::canvas::{self, gradient, Frame, LineCap, LineDash, LineJoin, Path, Stroke};
use iced::{Color, Element, Length, Point, Rectangle, Renderer, Theme};

/// The values of one series, oldest first, under a ceiling, spread over `slots` places.
#[derive(Debug, Clone)]
pub struct Chart {
    pub values: Vec<f64>,
    pub ceiling: f64,
    pub slots: usize,
    pub line: Color,
    pub grid: Color,
}

/// The chart as an element `height` tall.
pub fn chart<'a, M: 'a>(chart: Chart, height: f32) -> Element<'a, M> {
    canvas::Canvas::new(chart)
        .width(Length::Fill)
        .height(Length::Fixed(height))
        .into()
}

impl Chart {
    /// The points inside `width` by `height`, the newest on the right edge.
    fn points(&self, width: f32, height: f32) -> Vec<Point> {
        if self.values.is_empty() || self.ceiling <= 0.0 {
            return Vec::new();
        }
        let slots = self.slots.max(self.values.len()).max(2);
        let step = width / (slots - 1) as f32;
        let first = slots - self.values.len();
        self.values
            .iter()
            .enumerate()
            .map(|(at, value)| {
                let share = (value / self.ceiling).clamp(0.0, 1.0) as f32;
                Point::new(
                    (first + at) as f32 * step,
                    2.5 + (height - 5.0) * (1.0 - share),
                )
            })
            .collect()
    }
}

impl<M> canvas::Program<M> for Chart {
    type State = ();

    fn draw(
        &self,
        _: &(),
        renderer: &Renderer,
        _: &Theme,
        bounds: Rectangle,
        _: mouse::Cursor,
    ) -> Vec<canvas::Geometry> {
        let mut frame = Frame::new(renderer, bounds.size());
        let (width, height) = (bounds.width, bounds.height);
        for rule in 0..5 {
            let y = (2.0 + rule as f32 * (height - 4.0) / 4.0).floor() + 0.5;
            frame.stroke(
                &Path::line(Point::new(0.0, y), Point::new(width, y)),
                Stroke {
                    line_dash: LineDash {
                        segments: &[4.0, 4.0],
                        offset: 0,
                    },
                    ..Stroke::default().with_color(self.grid).with_width(1.0)
                },
            );
        }
        let points = self.points(width - 3.5, height);
        let (Some(first), Some(last)) = (points.first().copied(), points.last().copied()) else {
            return vec![frame.into_geometry()];
        };
        let area = Path::new(|path| {
            path.move_to(Point::new(first.x, height));
            for point in &points {
                path.line_to(*point);
            }
            path.line_to(Point::new(last.x, height));
            path.close();
        });
        let fade = gradient::Linear::new(Point::new(0.0, 0.0), Point::new(0.0, height))
            .add_stop(
                0.0,
                Color {
                    a: 0.34,
                    ..self.line
                },
            )
            .add_stop(
                1.0,
                Color {
                    a: 0.018,
                    ..self.line
                },
            );
        frame.fill(&area, fade);
        if points.len() > 1 {
            let line = Path::new(|path| {
                path.move_to(first);
                for point in &points[1..] {
                    path.line_to(*point);
                }
            });
            frame.stroke(
                &line,
                Stroke {
                    line_join: LineJoin::Round,
                    ..Stroke::default()
                        .with_color(self.line)
                        .with_width(2.0)
                        .with_line_cap(LineCap::Round)
                },
            );
        }
        frame.fill(&Path::circle(last, 3.2), self.line);
        vec![frame.into_geometry()]
    }
}
