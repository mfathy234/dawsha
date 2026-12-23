//! Bringing one part of a scroll region into view: where it sits is read from the laid out widgets.

use iced::advanced::widget::operation::{Operation, Outcome, Scrollable};
use iced::widget::Id;
use iced::{Rectangle, Vector};

/// The room kept above what is brought into view.
const ROOM: f32 = 8.0;

/// Finds how far the region `scroll` must be scrolled for `target` to show. Nothing comes out when it already shows.
pub struct Reveal {
    scroll: Id,
    target: Id,
    view: Option<(Rectangle, Vector)>,
    found: Option<Rectangle>,
}

impl Reveal {
    pub fn new(scroll: Id, target: Id) -> Self {
        Self {
            scroll,
            target,
            view: None,
            found: None,
        }
    }
}

impl Operation<f32> for Reveal {
    fn traverse(&mut self, operate: &mut dyn FnMut(&mut dyn Operation<f32>)) {
        operate(self);
    }

    fn container(&mut self, id: Option<&Id>, bounds: Rectangle) {
        if id == Some(&self.target) {
            self.found = Some(bounds);
        }
    }

    fn scrollable(
        &mut self,
        id: Option<&Id>,
        bounds: Rectangle,
        _content_bounds: Rectangle,
        translation: Vector,
        _state: &mut dyn Scrollable,
    ) {
        if id == Some(&self.scroll) {
            self.view = Some((bounds, translation));
        }
    }

    fn finish(&self) -> Outcome<f32> {
        let (Some((view, translation)), Some(found)) = (self.view, self.found) else {
            return Outcome::None;
        };
        let top = found.y - view.y;
        let shown = top >= translation.y && top + found.height <= translation.y + view.height;
        if shown {
            Outcome::None
        } else {
            Outcome::Some((top - ROOM).max(0.0))
        }
    }
}
