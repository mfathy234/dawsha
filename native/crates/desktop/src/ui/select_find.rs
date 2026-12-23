//! Walks a thread's widgets for the text block nearest to a point, through the scrolled lists around it.

use iced::advanced::widget::operation::Scrollable;
use iced::advanced::widget::{Id, Operation};
use iced::{Point, Rectangle, Vector};

/// Finds the block nearest to a point and asks it something.
pub(super) struct Nearest<F, T> {
    point: Point,
    ask: F,
    best: Option<((f32, f32), T)>,
    offset: Vector,
    clip: Rectangle,
    next: Option<(Vector, Rectangle)>,
}

impl<F, T> Nearest<F, T> {
    pub fn new(point: Point, ask: F, clip: Rectangle) -> Self {
        Self {
            point,
            ask,
            best: None,
            offset: Vector::ZERO,
            clip,
            next: None,
        }
    }

    pub fn found(self) -> Option<T> {
        self.best.map(|(_, found)| found)
    }
}

impl<F, T> Operation for Nearest<F, T>
where
    F: FnMut(&mut dyn std::any::Any, Point) -> Option<T> + Send,
    T: Send,
{
    fn traverse(&mut self, operate: &mut dyn FnMut(&mut dyn Operation)) {
        let outer = (self.offset, self.clip);
        if let Some((by, clip)) = self.next.take() {
            self.offset = self.offset + by;
            self.clip = clip;
        }
        operate(self);
        (self.offset, self.clip) = outer;
    }

    fn scrollable(
        &mut self,
        _id: Option<&Id>,
        bounds: Rectangle,
        _content: Rectangle,
        translation: Vector,
        _state: &mut dyn Scrollable,
    ) {
        let shown = (bounds - self.offset).intersection(&self.clip);
        self.next = Some((translation, shown.unwrap_or_default()));
    }

    fn custom(&mut self, _id: Option<&Id>, bounds: Rectangle, state: &mut dyn std::any::Any) {
        let placed = bounds - self.offset;
        let Some(shown) = placed.intersection(&self.clip) else {
            return;
        };
        let apart = |at: f32, from: f32, size: f32| (from - at).max(at - from - size).max(0.0);
        let distance = (
            apart(self.point.y, shown.y, shown.height),
            apart(self.point.x, shown.x, shown.width),
        );
        if self
            .best
            .as_ref()
            .is_some_and(|(best, _)| *best <= distance)
        {
            return;
        }
        let inside = Point::new(
            self.point.x.clamp(shown.x, shown.x + shown.width) - placed.x,
            self.point.y.clamp(shown.y, shown.y + shown.height - 1.0) - placed.y,
        );
        if let Some(found) = (self.ask)(state, inside) {
            self.best = Some((distance, found));
        }
    }
}
