//! The ring beside a piece of news: it closes into a tick when something finished, or into a cross when it
//! stopped. It asks for frames only while it is drawing itself.

use super::motion;
use iced::widget::canvas::{self, path::Arc, Frame, LineCap, LineJoin, Path, Stroke};
use iced::{
    mouse, window, Color, Element, Event, Length, Point, Radians, Rectangle, Renderer, Theme,
};
use std::f32::consts::{FRAC_PI_2, TAU};
use std::time::{Duration, Instant};

const CLOSE_AFTER: Duration = Duration::from_millis(100);
const CLOSE: Duration = Duration::from_millis(500);
const MARK_AFTER: Duration = Duration::from_millis(520);
const MARK: Duration = Duration::from_millis(220);

#[derive(Debug, Clone, Copy)]
struct Ring {
    color: Color,
    track: Color,
    failed: bool,
    /// A new number draws it again.
    key: u64,
}

/// A ring `side` wide in `color` on `track`, with a tick, or a cross when `failed`.
pub fn ring<'a, M: 'a>(
    side: f32,
    color: Color,
    track: Color,
    failed: bool,
    key: u64,
) -> Element<'a, M> {
    canvas::Canvas::new(Ring {
        color,
        track,
        failed,
        key,
    })
    .width(Length::Fixed(side))
    .height(Length::Fixed(side))
    .into()
}

#[derive(Debug, Clone, Copy)]
struct Share {
    color: Color,
    track: Color,
    share: f32,
}

/// A still ring `side` wide, filled `share` of the way round.
pub fn share_ring<'a, M: 'a>(side: f32, color: Color, track: Color, share: f32) -> Element<'a, M> {
    canvas::Canvas::new(Share {
        color,
        track,
        share: share.clamp(0.0, 1.0),
    })
    .width(Length::Fixed(side))
    .height(Length::Fixed(side))
    .into()
}

impl<M> canvas::Program<M> for Share {
    type State = ();

    fn draw(
        &self,
        _state: &Self::State,
        renderer: &Renderer,
        _theme: &Theme,
        bounds: Rectangle,
        _cursor: mouse::Cursor,
    ) -> Vec<canvas::Geometry> {
        let mut frame = Frame::new(renderer, bounds.size());
        let unit = bounds.width / 28.0;
        let (centre, radius) = (Point::new(14.0 * unit, 14.0 * unit), 11.0 * unit);
        let stroke = |color: Color| Stroke {
            line_cap: LineCap::Round,
            ..Stroke::default().with_color(color).with_width(3.0 * unit)
        };
        frame.stroke(&Path::circle(centre, radius), stroke(self.track));
        if self.share > 0.0 {
            let round = Path::new(|path| {
                path.arc(Arc {
                    center: centre,
                    radius,
                    start_angle: Radians(-FRAC_PI_2),
                    end_angle: Radians(-FRAC_PI_2 + TAU * self.share),
                });
            });
            frame.stroke(&round, stroke(self.color));
        }
        vec![frame.into_geometry()]
    }
}

impl<M> canvas::Program<M> for Ring {
    type State = Option<(u64, Instant)>;

    fn update(
        &self,
        state: &mut Self::State,
        event: &Event,
        _bounds: Rectangle,
        _cursor: mouse::Cursor,
    ) -> Option<canvas::Action<M>> {
        if !matches!(event, Event::Window(window::Event::RedrawRequested(_))) {
            return None;
        }
        if state.is_none_or(|(key, _)| key != self.key) {
            *state = Some((self.key, Instant::now()));
        }
        state
            .filter(|(_, since)| motion::moving(*since, MARK_AFTER + MARK))
            .map(|_| canvas::Action::request_redraw())
    }

    fn draw(
        &self,
        state: &Self::State,
        renderer: &Renderer,
        _theme: &Theme,
        bounds: Rectangle,
        _cursor: mouse::Cursor,
    ) -> Vec<canvas::Geometry> {
        let mut frame = Frame::new(renderer, bounds.size());
        let since = state.map_or_else(Instant::now, |(_, since)| since);
        let unit = bounds.width / 28.0;
        let at = |x: f32, y: f32| Point::new(x * unit, y * unit);
        let stroke = |color: Color| Stroke {
            line_cap: LineCap::Round,
            line_join: LineJoin::Round,
            ..Stroke::default().with_color(color).with_width(2.5 * unit)
        };
        let (centre, radius) = (at(14.0, 14.0), 11.0 * unit);
        frame.stroke(&Path::circle(centre, radius), stroke(self.track));
        let closed = 0.68 + 0.32 * motion::eased(since + CLOSE_AFTER, CLOSE);
        let round = Path::new(|path| {
            path.arc(Arc {
                center: centre,
                radius,
                start_angle: Radians(-FRAC_PI_2),
                end_angle: Radians(-FRAC_PI_2 + TAU * closed),
            });
        });
        frame.stroke(&round, stroke(self.color));
        let drawn = motion::eased(since + MARK_AFTER, MARK);
        let lines: [[(f32, f32); 2]; 2] = if self.failed {
            [[(10.5, 10.5), (17.5, 17.5)], [(17.5, 10.5), (10.5, 17.5)]]
        } else {
            [[(9.5, 14.5), (12.5, 17.5)], [(12.5, 17.5), (18.5, 11.0)]]
        };
        for (first, [from, to]) in [0.0, 1.0].into_iter().zip(lines) {
            let share = (drawn * 2.0 - first).clamp(0.0, 1.0);
            if share > 0.0 {
                let end = at(
                    from.0 + (to.0 - from.0) * share,
                    from.1 + (to.1 - from.1) * share,
                );
                frame.stroke(&Path::line(at(from.0, from.1), end), stroke(self.color));
            }
        }
        vec![frame.into_geometry()]
    }
}
