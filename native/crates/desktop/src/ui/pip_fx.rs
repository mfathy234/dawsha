//! Draws Pip's hearts and confetti over the window, from where Pip stands. It takes no pointer.

use crate::pip_fx::Particle;
use iced::widget::canvas as canvas_widget;
use iced::widget::canvas::{self, Frame, Path};
use iced::{
    mouse, window, Color, Element, Event, Length, Point, Rectangle, Renderer, Size, Theme, Vector,
};
use std::time::Instant;

const CHEEK: Color = Color::from_rgb8(0xff, 0x9f, 0xb2);
const CONFETTI: [Color; 5] = [
    Color::from_rgb8(0x34, 0xd3, 0x99),
    Color::from_rgb8(0x72, 0xb4, 0xff),
    Color::from_rgb8(0xff, 0xa5, 0x4f),
    Color::from_rgb8(0xff, 0x9f, 0xb2),
    Color::from_rgb8(0xc4, 0xb5, 0xfd),
];

/// The particles of a Pip `size` pixels square whose top left is at `origin`.
pub fn effects<'a, M: 'a>(particles: Vec<Particle>, origin: Point, size: f32) -> Element<'a, M> {
    canvas_widget(Fx {
        particles,
        origin,
        size,
    })
    .width(Length::Fill)
    .height(Length::Fill)
    .into()
}

struct Fx {
    particles: Vec<Particle>,
    origin: Point,
    size: f32,
}

impl<M> canvas::Program<M> for Fx {
    type State = ();

    fn update(
        &self,
        _state: &mut (),
        event: &Event,
        _bounds: Rectangle,
        _cursor: mouse::Cursor,
    ) -> Option<canvas::Action<M>> {
        let Event::Window(window::Event::RedrawRequested(now)) = event else {
            return None;
        };
        self.particles
            .iter()
            .any(|p| now.saturating_duration_since(p.born) < p.life())
            .then(canvas::Action::request_redraw)
    }

    fn draw(
        &self,
        _state: &(),
        renderer: &Renderer,
        _theme: &Theme,
        bounds: Rectangle,
        _cursor: mouse::Cursor,
    ) -> Vec<canvas::Geometry> {
        let now = Instant::now();
        let mut frame = Frame::new(renderer, bounds.size());
        for particle in &self.particles {
            if now < particle.born {
                continue;
            }
            let age = now.duration_since(particle.born).as_secs_f32();
            let done = (age / particle.life().as_secs_f32()).min(1.0);
            // Fast at first, then settling.
            let moved = 1.0 - (1.0 - done) * (1.0 - done);
            let at = Vector::new(
                self.origin.x + particle.x * self.size + particle.dx * moved,
                self.origin.y + particle.y * self.size + particle.dy * moved,
            );
            let fade = if particle.heart {
                (done / 0.15).min(1.0) * (1.0 - done)
            } else {
                1.0 - done
            };
            frame.with_save(|frame| {
                frame.translate(at);
                if particle.heart {
                    frame.scale(0.8 * (0.4 + 0.6 * moved));
                    frame.translate(Vector::new(-10.0, -9.0));
                    let color = Color { a: fade, ..CHEEK };
                    frame.fill(&heart(), color);
                } else {
                    frame.rotate((particle.turn * moved).to_radians());
                    let color = Color {
                        a: fade,
                        ..CONFETTI[particle.color % CONFETTI.len()]
                    };
                    frame.fill(
                        &Path::rounded_rectangle(
                            Point::new(-3.0, -4.5),
                            Size::new(6.0, 9.0),
                            2.0.into(),
                        ),
                        color,
                    );
                }
            });
        }
        vec![frame.into_geometry()]
    }
}

fn heart() -> Path {
    Path::new(|path| {
        path.move_to(Point::new(10.0, 17.0));
        path.bezier_curve_to(
            Point::new(-6.0, 7.0),
            Point::new(3.0, -2.0),
            Point::new(10.0, 4.0),
        );
        path.bezier_curve_to(
            Point::new(17.0, -2.0),
            Point::new(26.0, 7.0),
            Point::new(10.0, 17.0),
        );
        path.close();
    })
}
