//! The usage rings of the top bar: one small ring per agent, with the used share beside it.

use super::look::{Ink, Look};
use super::typo::{line, Role};
use iced::mouse;
use iced::widget::canvas::{self, path::Arc, Frame, LineCap, Path, Stroke};
use iced::widget::Canvas;
use iced::{Color, Element, Length, Point, Radians, Rectangle, Renderer, Theme};

/// The side of one ring.
pub const RING: f32 = 18.0;
const STROKE: f32 = 2.4;

/// How close a limit window is to its end.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Stage {
    /// Under 80 percent.
    Ok,
    /// From 80 percent.
    Warn,
    /// From 95 percent.
    Danger,
}

impl Stage {
    /// The stage of a used share, judged before it is rounded for reading.
    pub fn of(percent: f64) -> Self {
        if percent >= 95.0 {
            Self::Danger
        } else if percent >= 80.0 {
            Self::Warn
        } else {
            Self::Ok
        }
    }
}

#[derive(Debug, Clone, Copy)]
struct Ring {
    share: f32,
    track: Color,
    arc: Color,
}

/// A ring filled to `percent`.
pub fn ring<'a, M: 'a>(look: &Look, percent: u8, stage: Stage) -> Element<'a, M> {
    let arc = match stage {
        Stage::Ok => look.bar_ink(),
        Stage::Warn => look.p.needs,
        Stage::Danger => look.p.err,
    };
    Canvas::new(Ring {
        share: f32::from(percent.min(100)) / 100.0,
        track: look.line_strong,
        arc,
    })
    .width(Length::Fixed(RING))
    .height(Length::Fixed(RING))
    .into()
}

/// The used share written beside its ring.
pub fn ring_percent<'a, M: 'a>(look: &Look, percent: u8, stage: Stage) -> Element<'a, M> {
    let ink = match stage {
        Stage::Ok => Ink::Text,
        Stage::Warn => Ink::Needs,
        Stage::Danger => Ink::Danger,
    };
    line(look, Role::Secondary, ink, format!("{percent}%"))
        .font(super::fonts::ui_medium())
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
        let radius = (bounds.width - STROKE) / 2.0;
        let stroke = |color| {
            Stroke::default()
                .with_width(STROKE)
                .with_color(color)
                .with_line_cap(LineCap::Round)
        };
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
        vec![frame.into_geometry()]
    }
}
