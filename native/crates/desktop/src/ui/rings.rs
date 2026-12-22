//! The usage rings of the top bar: one small ring per limit window, lettered "5h" or "W".

use super::look::Look;
use super::typo::Role;
use iced::mouse;
use iced::widget::canvas::{self, path::Arc, Frame, Path, Stroke};
use iced::widget::Canvas;
use iced::{Color, Element, Length, Point, Radians, Rectangle, Renderer, Theme};

/// The side of one ring.
pub const RING: f32 = 24.0;

#[derive(Debug, Clone, Copy)]
struct Ring {
    share: f32,
    letter: &'static str,
    track: Color,
    arc: Color,
    ink: Color,
}

/// A ring filled to `percent`: amber from 70, red from 90.
pub fn ring<'a, M: 'a>(look: &Look, percent: u8, letter: &'static str) -> Element<'a, M> {
    let arc = match percent {
        90.. => look.p.err,
        70.. => look.p.needs,
        _ => look.p.accent,
    };
    Canvas::new(Ring {
        share: f32::from(percent.min(100)) / 100.0,
        letter,
        track: look.line_strong,
        arc,
        ink: look.p.text2,
    })
    .width(Length::Fixed(RING))
    .height(Length::Fixed(RING))
    .into()
}

impl<M> canvas::Program<M> for Ring {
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
        let centre = Point::new(bounds.width / 2.0, bounds.height / 2.0);
        let radius = bounds.width / 2.0 - 2.0;
        let stroke = |color| Stroke::default().with_width(2.5).with_color(color);
        frame.stroke(&Path::circle(centre, radius), stroke(self.track));
        if self.share > 0.0 {
            let top = -std::f32::consts::FRAC_PI_2;
            let path = Path::new(|p| {
                p.arc(Arc {
                    center: centre,
                    radius,
                    start_angle: Radians(top),
                    end_angle: Radians(top + self.share * std::f32::consts::TAU),
                });
            });
            frame.stroke(&path, stroke(self.arc));
        }
        frame.fill_text(canvas::Text {
            content: self.letter.to_string(),
            position: centre,
            color: self.ink,
            size: 8.5.into(),
            font: Role::Mono.metrics().2,
            align_x: iced::alignment::Horizontal::Center.into(),
            align_y: iced::alignment::Vertical::Center,
            ..canvas::Text::default()
        });
        vec![frame.into_geometry()]
    }
}
