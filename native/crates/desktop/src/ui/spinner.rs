//! A small loading spinner: an arc that turns once every 900 ms, drawn on the canvas in the
//! muted text colour. Under reduced motion it stays still, as a static arc.

use super::look::Look;
use super::motion;
use iced::mouse;
use iced::widget::canvas::{self, path::Arc, Frame, LineCap, Path, Stroke};
use iced::widget::Canvas;
use iced::{window, Event};
use iced::{Color, Element, Length, Point, Radians, Rectangle, Renderer, Theme};
use std::f32::consts::{PI, TAU};
use std::sync::OnceLock;
use std::time::{Duration, Instant};

/// The spinner's diameter.
pub const SIZE: f32 = 14.0;
/// How long one turn takes.
pub const TURN: Duration = Duration::from_millis(900);
/// The arc covers three quarters of the circle, so the turning reads.
const SWEEP: f32 = PI * 1.5;
const WIDTH: f32 = 2.0;
/// The time between two pictures of the turning arc.
const FRAME: Duration = Duration::from_millis(33);

static START: OnceLock<Instant> = OnceLock::new();

/// The spinner's start angle, in radians, after `elapsed`: one full turn every `TURN`, wrapping
/// back to zero, and zero throughout under reduced motion.
pub fn spinner_angle(elapsed: Duration, reduced: bool) -> f32 {
    if reduced {
        return 0.0;
    }
    (elapsed.as_secs_f32() / TURN.as_secs_f32()).fract() * TAU
}

/// The spinner, in the muted text colour.
pub fn spinner<'a, M: 'a>(look: &Look) -> Element<'a, M> {
    Canvas::new(Spinner {
        color: look.p.text3,
    })
    .width(Length::Fixed(SIZE))
    .height(Length::Fixed(SIZE))
    .into()
}

struct Spinner {
    color: Color,
}

impl<M> canvas::Program<M> for Spinner {
    type State = ();

    fn update(
        &self,
        _state: &mut (),
        event: &Event,
        _bounds: Rectangle,
        _cursor: mouse::Cursor,
    ) -> Option<canvas::Action<M>> {
        let drawn = matches!(event, Event::Window(window::Event::RedrawRequested(_)));
        (drawn && !motion::reduced())
            .then(|| canvas::Action::request_redraw_at(Instant::now() + FRAME))
    }

    fn draw(
        &self,
        _state: &(),
        renderer: &Renderer,
        _theme: &Theme,
        bounds: Rectangle,
        _cursor: mouse::Cursor,
    ) -> Vec<canvas::Geometry> {
        let mut frame = Frame::new(renderer, bounds.size());
        let start = spinner_angle(START.get_or_init(Instant::now).elapsed(), motion::reduced());
        let center = Point::new(bounds.width / 2.0, bounds.height / 2.0);
        let radius = bounds.width.min(bounds.height) / 2.0 - WIDTH / 2.0;
        let arc = Path::new(|path| {
            path.arc(Arc {
                center,
                radius,
                start_angle: Radians(start),
                end_angle: Radians(start + SWEEP),
            });
        });
        let stroke = Stroke::default()
            .with_color(self.color)
            .with_width(WIDTH)
            .with_line_cap(LineCap::Round);
        frame.stroke(&arc, stroke);
        vec![frame.into_geometry()]
    }
}
