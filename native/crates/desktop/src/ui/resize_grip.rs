//! The corner a card is resized by: two short diagonal strokes, dragged like a window's corner. It reports how far the
//! pointer went since it was taken, also while the pointer is outside it.

use super::look::Look;
use iced::widget::canvas::{self, Action, Frame, LineCap, Path, Stroke};
use iced::{mouse, Color, Element, Event, Length, Point, Rectangle, Renderer, Theme, Vector};

const SIZE: f32 = 22.0;
const INSET: f32 = 8.0;
const LONG: f32 = 10.0;
const SHORT: f32 = 5.0;

struct Grip<'a, M> {
    color: Color,
    taken: Color,
    on_start: M,
    on_drag: Box<dyn Fn(Vector) -> M + 'a>,
    on_end: M,
}

#[derive(Default)]
struct Held {
    down: bool,
    from: Option<Point>,
}

impl<M: Clone> canvas::Program<M> for Grip<'_, M> {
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
                *held = Held {
                    down: true,
                    from: None,
                };
                Some(Action::publish(self.on_start.clone()).and_capture())
            }
            mouse::Event::CursorMoved { position } if held.down => {
                let from = *held.from.get_or_insert(*position);
                Some(Action::publish((self.on_drag)(*position - from)).and_capture())
            }
            mouse::Event::ButtonReleased(mouse::Button::Left) if held.down => {
                *held = Held::default();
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
        let color = if held.down || cursor.is_over(bounds) {
            self.taken
        } else {
            self.color
        };
        // Both strokes keep `INSET` from the corner, clear of the card's round border.
        let far = SIZE - INSET;
        let edge = Path::new(|path| {
            for length in [LONG, SHORT] {
                path.move_to(Point::new(far, far - length));
                path.line_to(Point::new(far - length, far));
            }
        });
        let stroke = Stroke::default()
            .with_color(color)
            .with_width(2.0)
            .with_line_cap(LineCap::Round);
        frame.stroke(&edge, stroke);
        vec![frame.into_geometry()]
    }

    fn mouse_interaction(
        &self,
        held: &Held,
        bounds: Rectangle,
        cursor: mouse::Cursor,
    ) -> mouse::Interaction {
        if held.down || cursor.is_over(bounds) {
            mouse::Interaction::ResizingDiagonallyDown
        } else {
            mouse::Interaction::default()
        }
    }
}

/// The resize corner of a card.
pub fn resize_grip<'a, M: Clone + 'a>(
    look: &Look,
    on_start: M,
    on_drag: impl Fn(Vector) -> M + 'a,
    on_end: M,
) -> Element<'a, M> {
    iced::widget::canvas(Grip {
        color: look.p.text3,
        taken: look.p.accent,
        on_start,
        on_drag: Box::new(on_drag),
        on_end,
    })
    .width(Length::Fixed(SIZE))
    .height(Length::Fixed(SIZE))
    .into()
}
