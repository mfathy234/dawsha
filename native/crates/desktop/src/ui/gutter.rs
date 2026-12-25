//! The strip between two grid panes that resizes them: drag, double-click to reset.

use super::look::Look;
use iced::widget::canvas::{self, Action, Frame};
use iced::{mouse, Color, Element, Event, Length, Point, Rectangle, Renderer, Size, Theme, Vector};
use std::time::{Duration, Instant};

const DOUBLE_CLICK: Duration = Duration::from_millis(400);
const LINE: f32 = 2.0;
/// The length of a quiet grip.
const GRIP: f32 = 32.0;

struct Gutter<'a, M> {
    color: Color,
    across: bool,
    focused: bool,
    /// A short quiet mark at the middle in place of a line along the whole gap.
    grip: bool,
    on_start: M,
    on_drag: Box<dyn Fn(f32) -> M + 'a>,
    on_end: M,
    on_reset: M,
}

#[derive(Default)]
struct Held {
    from: Option<Point>,
    pressed: Option<Instant>,
}

impl<M: Clone> canvas::Program<M> for Gutter<'_, M> {
    type State = Held;

    fn update(
        &self,
        held: &mut Held,
        event: &Event,
        bounds: Rectangle,
        cursor: mouse::Cursor,
    ) -> Option<Action<M>> {
        let Event::Mouse(event) = event else {
            return None;
        };
        match event {
            mouse::Event::ButtonPressed(mouse::Button::Left) if cursor.is_over(bounds) => {
                let twice = held.pressed.is_some_and(|at| at.elapsed() < DOUBLE_CLICK);
                held.pressed = (!twice).then(Instant::now);
                if twice {
                    return Some(Action::publish(self.on_reset.clone()).and_capture());
                }
                held.from = cursor.position();
                Some(Action::publish(self.on_start.clone()).and_capture())
            }
            mouse::Event::CursorMoved { position } => {
                let moved = *position - held.from?;
                let delta = if self.across { moved.x } else { moved.y };
                Some(Action::publish((self.on_drag)(delta)).and_capture())
            }
            mouse::Event::ButtonReleased(mouse::Button::Left) => {
                held.from.take()?;
                Some(Action::publish(self.on_end.clone()))
            }
            _ => None,
        }
    }

    fn draw(
        &self,
        held: &Held,
        renderer: &Renderer,
        _theme: &Theme,
        bounds: Rectangle,
        cursor: mouse::Cursor,
    ) -> Vec<canvas::Geometry> {
        let mut frame = Frame::new(renderer, bounds.size());
        if self.focused || held.from.is_some() || cursor.is_over(bounds) {
            let (at, size) = if self.grip {
                let x = (bounds.width - LINE) / 2.0;
                let y = ((bounds.height - GRIP) / 2.0).max(0.0);
                (Point::new(x, y), Size::new(LINE, GRIP.min(bounds.height)))
            } else if self.across {
                let x = (bounds.width - LINE) / 2.0;
                (Point::new(x, 0.0), Size::new(LINE, bounds.height))
            } else {
                let y = (bounds.height - LINE) / 2.0;
                (Point::new(0.0, y), Size::new(bounds.width, LINE))
            };
            let color = Color {
                a: if self.grip { 1.0 } else { 0.7 },
                ..self.color
            };
            frame.fill_rectangle(at, size, color);
        }
        vec![frame.into_geometry()]
    }

    fn mouse_interaction(
        &self,
        held: &Held,
        bounds: Rectangle,
        cursor: mouse::Cursor,
    ) -> mouse::Interaction {
        match (held.from.is_some() || cursor.is_over(bounds), self.across) {
            (false, _) => mouse::Interaction::default(),
            (true, true) => mouse::Interaction::ResizingHorizontally,
            (true, false) => mouse::Interaction::ResizingVertically,
        }
    }
}

/// A gutter of `size`. `across` moves left and right; `on_drag` gets how far it went since the press.
#[allow(clippy::too_many_arguments)]
pub fn gutter<'a, M: Clone + 'a>(
    look: &Look,
    size: Vector,
    across: bool,
    focused: bool,
    on_start: M,
    on_drag: impl Fn(f32) -> M + 'a,
    on_end: M,
    on_reset: M,
) -> Element<'a, M> {
    iced::widget::canvas(Gutter {
        color: look.field_focus,
        across,
        focused,
        grip: false,
        on_start,
        on_drag: Box::new(on_drag),
        on_end,
        on_reset,
    })
    .width(Length::Fixed(size.x))
    .height(Length::Fixed(size.y))
    .into()
}

/// The gap beside a docked column, `size` large: dragged left and right, with a short quiet grip at its middle
/// while the pointer is on it.
pub fn grip<'a, M: Clone + 'a>(
    look: &Look,
    size: Vector,
    on_start: M,
    on_drag: impl Fn(f32) -> M + 'a,
    on_end: M,
    on_reset: M,
) -> Element<'a, M> {
    iced::widget::canvas(Gutter {
        color: look.p.text3,
        across: true,
        focused: false,
        grip: true,
        on_start,
        on_drag: Box::new(on_drag),
        on_end,
        on_reset,
    })
    .width(Length::Fixed(size.x))
    .height(Length::Fixed(size.y))
    .into()
}
