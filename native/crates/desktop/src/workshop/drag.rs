//! A press on the building until it is let go: a look around when the pointer goes far enough, else a click.

use iced::{mouse, Point, Vector};

/// How far the pointer may go in a click.
const FAR: f32 = 6.0;

pub struct Drag {
    /// The button that is down.
    pub button: mouse::Button,
    /// Where it was pressed.
    pub from: Point,
    last: Point,
    /// Where the pointer is from the press, and how far away it was at most.
    gone: Vector,
    far: f32,
    /// The button is up, but that was not told here yet.
    up: bool,
}

impl Drag {
    pub fn new(from: Point, button: mouse::Button) -> Self {
        Self {
            button,
            from,
            last: from,
            gone: Vector::ZERO,
            far: 0.0,
            up: false,
        }
    }

    /// Whether it is a look around and no click.
    pub fn on(&self) -> bool {
        self.far > FAR
    }

    /// Follows the pointer. Says how far it went since the last time.
    pub fn follow(&mut self, cursor: mouse::Cursor) -> Vector {
        // A card may have opened under the pointer: the look goes on all the same.
        let at = cursor.land().position();
        let by = match (iced_winit::pointer_moved(), at) {
            (Some((x, y)), _) => Vector::new(x, y),
            (None, Some(at)) => at - self.last,
            (None, None) => Vector::ZERO,
        };
        self.last = at.unwrap_or(self.last);
        self.gone += by;
        self.far = self.far.max(self.gone.x.hypot(self.gone.y));
        by
    }

    /// Whether the button came up over something else, so that nobody tells of it here. Asked once a picture: the
    /// news of a click may come one picture after the button.
    pub fn lost(&mut self) -> bool {
        let up = !iced_winit::pointer_held();
        std::mem::replace(&mut self.up, up) && up
    }
}
