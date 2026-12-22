//! The usage rings of the top bar: one small ring per limit window, lettered "5h" or "W",
//! with the used share beside it.

use super::look::{Ink, Look};
use super::typo::{line, Role};
use iced::mouse;
use iced::widget::canvas::{self, path::Arc, Frame, LineCap, Path, Stroke};
use iced::widget::Canvas;
use iced::{Color, Element, Length, Point, Radians, Rectangle, Renderer, Theme};

/// The side of one ring.
pub const RING: f32 = 24.0;
/// The side of the small, unlettered ring of a narrow top bar.
pub const RING_SMALL: f32 = 18.0;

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
    letter: Option<&'static str>,
    stroke: f32,
    track: Color,
    arc: Color,
    ink: Color,
}

/// A ring filled to `percent`. A ring without a letter is the small one.
pub fn ring<'a, M: 'a>(
    look: &Look,
    percent: u8,
    stage: Stage,
    letter: Option<&'static str>,
) -> Element<'a, M> {
    let (arc, ink) = match stage {
        Stage::Ok => (look.p.accent, look.p.text2),
        Stage::Warn => (look.p.needs, look.p.needs),
        Stage::Danger => (look.p.err, look.p.err),
    };
    let (side, stroke) = if letter.is_some() {
        (RING, 2.5)
    } else {
        (RING_SMALL, 2.0)
    };
    Canvas::new(Ring {
        share: f32::from(percent.min(100)) / 100.0,
        letter,
        stroke,
        track: look.line_strong,
        arc,
        ink,
    })
    .width(Length::Fixed(side))
    .height(Length::Fixed(side))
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
        let radius = (bounds.width - self.stroke) / 2.0 - 0.5;
        let stroke = |color| {
            Stroke::default()
                .with_width(self.stroke)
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
        if let Some(letter) = self.letter {
            frame.fill_text(canvas::Text {
                content: letter.to_string(),
                position: centre,
                color: self.ink,
                size: 8.5.into(),
                font: Role::Mono.metrics().2,
                align_x: iced::alignment::Horizontal::Center.into(),
                align_y: iced::alignment::Vertical::Center,
                ..canvas::Text::default()
            });
        }
        vec![frame.into_geometry()]
    }
}

#[cfg(test)]
mod tests {
    use super::Stage;

    #[test]
    fn a_window_warns_from_80_and_is_in_danger_from_95() {
        for (percent, stage) in [
            (0.0, Stage::Ok),
            (79.6, Stage::Ok),
            (80.0, Stage::Warn),
            (94.9, Stage::Warn),
            (95.0, Stage::Danger),
            (100.0, Stage::Danger),
        ] {
            assert_eq!(Stage::of(percent), stage, "{percent}");
        }
    }
}
