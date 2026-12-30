//! The numbered pins over a picture being drawn on, and the press that drops one.

use super::look::Look;
use crate::drawing::model::Pt;
use crate::markup::{PIN, SHEET};
use iced::widget::canvas::{self, Action, Frame, Path, Text};
use iced::{alignment, mouse, Color, Event, Point, Rectangle, Renderer, Theme};

pub struct Pins<M> {
    /// In sheet units.
    at: Vec<Pt>,
    /// Sends where the press was, when the comment tool is the one in use.
    on_pin: Option<fn(Pt) -> M>,
    badge: Color,
    ink: Color,
}

impl<M> Pins<M> {
    pub fn new(look: &Look, at: Vec<Pt>, on_pin: Option<fn(Pt) -> M>) -> Self {
        Self {
            at,
            on_pin,
            badge: look.danger_fill,
            ink: look.on_danger_fill,
        }
    }
}

impl<M> canvas::Program<M> for Pins<M> {
    type State = ();

    fn update(
        &self,
        (): &mut (),
        event: &Event,
        bounds: Rectangle,
        cursor: mouse::Cursor,
    ) -> Option<Action<M>> {
        let on_pin = self.on_pin?;
        let Event::Mouse(mouse::Event::ButtonPressed(mouse::Button::Left)) = event else {
            return None;
        };
        let at = cursor.position_in(bounds)?;
        let scale = bounds.width.max(1.0) / SHEET;
        Some(Action::publish(on_pin([at.x / scale, at.y / scale])).and_capture())
    }

    fn draw(
        &self,
        (): &(),
        renderer: &Renderer,
        _theme: &Theme,
        bounds: Rectangle,
        _cursor: mouse::Cursor,
    ) -> Vec<canvas::Geometry> {
        let mut frame = Frame::new(renderer, bounds.size());
        let scale = bounds.width / SHEET;
        for (number, [x, y]) in self.at.iter().enumerate() {
            let middle = Point::new(x * scale, y * scale);
            frame.fill(&Path::circle(middle, (PIN * scale).max(9.0)), self.badge);
            frame.fill_text(Text {
                content: (number + 1).to_string(),
                position: middle,
                color: self.ink,
                size: 11.0.into(),
                font: super::fonts::printed(),
                align_x: alignment::Horizontal::Center.into(),
                align_y: alignment::Vertical::Center,
                ..Text::default()
            });
        }
        vec![frame.into_geometry()]
    }

    fn mouse_interaction(
        &self,
        (): &(),
        bounds: Rectangle,
        cursor: mouse::Cursor,
    ) -> mouse::Interaction {
        if self.on_pin.is_some() && cursor.is_over(bounds) {
            mouse::Interaction::Crosshair
        } else {
            mouse::Interaction::default()
        }
    }
}
