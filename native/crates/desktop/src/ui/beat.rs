//! The dot beside a question: it beats a few times when its pill comes up and then rests, so a question left
//! waiting costs nothing. It stays still under reduced motion.

use super::motion;
use iced::widget::canvas::{self, Frame, Path};
use iced::{mouse, window, Color, Element, Event, Length, Point, Rectangle, Renderer, Theme};
use std::f32::consts::TAU;
use std::time::{Duration, Instant};

const BEAT: Duration = Duration::from_millis(1800);
/// Whole beats, so it comes to rest at its own size.
const BEATS: u32 = 5;
const FRAME: Duration = Duration::from_millis(33);
const DOT: f32 = 10.0;
/// How much larger and fainter it is at the top of a beat.
const GROWS: f32 = 0.45;
const FADES: f32 = 0.35;

#[derive(Debug, Clone, Copy)]
struct Beat {
    color: Color,
}

pub fn beating_dot<'a, M: 'a>(color: Color) -> Element<'a, M> {
    let side = DOT * (1.0 + GROWS) + 1.0;
    canvas::Canvas::new(Beat { color })
        .width(Length::Fixed(side))
        .height(Length::Fixed(side))
        .into()
}

impl<M> canvas::Program<M> for Beat {
    type State = Option<Instant>;

    fn update(
        &self,
        state: &mut Self::State,
        event: &Event,
        _bounds: Rectangle,
        _cursor: mouse::Cursor,
    ) -> Option<canvas::Action<M>> {
        let Event::Window(window::Event::RedrawRequested(now)) = event else {
            return None;
        };
        let since = *state.get_or_insert(*now);
        motion::moving(since, BEAT * BEATS).then(|| canvas::Action::request_redraw_at(*now + FRAME))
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
        let share = match state {
            Some(since) if motion::moving(*since, BEAT * BEATS) => {
                let t = since.elapsed().as_secs_f32() / BEAT.as_secs_f32();
                (1.0 - (t.fract() * TAU).cos()) / 2.0
            }
            _ => 0.0,
        };
        let centre = Point::new(bounds.width / 2.0, bounds.height / 2.0);
        let dot = Path::circle(centre, DOT / 2.0 * (1.0 + GROWS * share));
        let color = Color {
            a: self.color.a * (1.0 - FADES * share),
            ..self.color
        };
        frame.fill(&dot, color);
        vec![frame.into_geometry()]
    }
}
