//! Moving the keyboard: one walk of the widget tree finds the stops, a second focuses the chosen
//! one and a third scrolls it into view. Nothing here runs unless Tab or an arrow was pressed.

use super::focus::{set_field, FocusState, Kind, LAYER};
use iced::advanced::widget::operation::{Focusable, Outcome, Scrollable};
use iced::advanced::widget::{Id, Operation};
use iced::widget::scrollable::AbsoluteOffset;
use iced::{Rectangle, Task, Vector};
use std::any::Any;

/// The room kept between a stop scrolled into view and the edge.
const MARGIN: f32 = 6.0;

/// Where the keyboard is asked to go.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Move {
    /// Tab.
    Next,
    /// Shift+Tab.
    Previous,
    /// Down in a list or menu.
    Down,
    /// Up in a list or menu.
    Up,
}

/// Moves the keyboard.
pub fn go<M: Send + 'static>(to: Move) -> Task<M> {
    iced::advanced::widget::operate(walk(to))
}

/// The operation behind [`go`], for a window driven without the runtime.
pub fn walk<M: Send + 'static>(to: Move) -> impl Operation<M> {
    Find {
        to,
        walk: Walk::default(),
        stops: Vec::new(),
        meta: None,
    }
}

/// Takes the keyboard away from every control and field.
pub fn leave<M: Send + 'static>() -> Task<M> {
    set_field(false);
    iced::advanced::widget::operate(iced::advanced::widget::operation::focusable::unfocus())
}

/// The layers and scrollables around the widget being visited.
#[derive(Default)]
struct Walk {
    layers: Vec<usize>,
    scrolls: Vec<usize>,
    next_layer: usize,
    next_scroll: usize,
    opening: Option<bool>,
}

impl Walk {
    fn container(&mut self, id: Option<&Id>) {
        self.opening = (id == Some(&Id::new(LAYER))).then_some(true);
    }

    fn scrollable(&mut self) {
        self.opening = Some(false);
    }

    fn enter(&mut self) -> Option<bool> {
        let opened = self.opening.take();
        match opened {
            Some(true) => {
                self.next_layer += 1;
                self.layers.push(self.next_layer);
            }
            Some(false) => {
                self.next_scroll += 1;
                self.scrolls.push(self.next_scroll);
            }
            None => {}
        }
        opened
    }

    fn leave(&mut self, opened: Option<bool>) {
        match opened {
            Some(true) => {
                self.layers.pop();
            }
            Some(false) => {
                self.scrolls.pop();
            }
            None => {}
        }
    }
}

struct Item {
    /// None for a text field, which is iced's own.
    control: Option<(Kind, bool)>,
    focused: bool,
    layer: usize,
    scrolls: Vec<usize>,
    bounds: Rectangle,
}

struct Find {
    to: Move,
    walk: Walk,
    stops: Vec<Item>,
    meta: Option<(Kind, bool)>,
}

impl<T: Send + 'static> Operation<T> for Find {
    fn traverse(&mut self, operate: &mut dyn FnMut(&mut dyn Operation<T>)) {
        let opened = self.walk.enter();
        operate(self);
        self.walk.leave(opened);
    }

    fn container(&mut self, id: Option<&Id>, _bounds: Rectangle) {
        self.walk.container(id);
    }

    fn scrollable(
        &mut self,
        _id: Option<&Id>,
        _bounds: Rectangle,
        _content: Rectangle,
        _translation: Vector,
        _state: &mut dyn Scrollable,
    ) {
        self.walk.scrollable();
    }

    fn custom(&mut self, _id: Option<&Id>, _bounds: Rectangle, state: &mut dyn Any) {
        if let Some(state) = state.downcast_ref::<FocusState>() {
            self.meta = Some((state.kind, state.danger));
        }
    }

    fn focusable(&mut self, _id: Option<&Id>, bounds: Rectangle, state: &mut dyn Focusable) {
        self.stops.push(Item {
            control: self.meta.take(),
            focused: state.is_focused(),
            layer: self.walk.layers.last().copied().unwrap_or(0),
            scrolls: self.walk.scrolls.clone(),
            bounds,
        });
    }

    fn finish(&self) -> Outcome<T> {
        let top = self.walk.next_layer;
        let here: Vec<usize> = (0..self.stops.len())
            .filter(|at| self.stops[*at].layer == top)
            .collect();
        let Some(target) = choose(&self.stops, &here, self.to) else {
            return Outcome::None;
        };
        let item = &self.stops[target];
        set_field(item.control.is_none());
        Outcome::Chain(Box::new(Give {
            walk: Walk::default(),
            at: 0,
            target,
            top,
            scrolls: item.scrolls.clone(),
            bounds: item.bounds,
        }))
    }
}

fn kind(item: &Item) -> Kind {
    item.control.map_or(Kind::Single, |(kind, _)| kind)
}

/// The stop to go to, as an index into `stops`; `here` are those of the topmost layer.
fn choose(stops: &[Item], here: &[usize], to: Move) -> Option<usize> {
    let count = here.len();
    if count == 0 {
        return None;
    }
    let current = here.iter().position(|at| stops[*at].focused);
    let forward = matches!(to, Move::Next | Move::Down);
    if matches!(to, Move::Down | Move::Up) {
        let from = current?;
        let wanted = kind(&stops[here[from]]);
        if wanted == Kind::Single {
            return None;
        }
        let same = |at: &&usize| kind(&stops[**at]) == wanted;
        return if forward {
            here[from + 1..].iter().find(same).copied()
        } else {
            here[..from].iter().rev().find(same).copied()
        };
    }
    let is_row = |at: usize| kind(&stops[here[at]]) == Kind::Row;
    let Some(from) = current else {
        let safe = |at: &&usize| !stops[**at].control.is_some_and(|(_, danger)| danger);
        return if forward {
            here.iter().find(safe).copied()
        } else {
            here.iter().rev().find(safe).copied()
        };
    };
    let step = |at: usize| {
        if forward {
            (at + 1) % count
        } else {
            (at + count - 1) % count
        }
    };
    let mut at = step(from);
    // A run of rows is one stop: leave it whole, and enter one at its first row.
    if is_row(from) {
        for _ in 0..count {
            let joined = if forward {
                at > from && (from + 1..=at).all(is_row)
            } else {
                at < from && (at..from).all(is_row)
            };
            if !joined {
                break;
            }
            at = step(at);
        }
    }
    if !forward && is_row(at) {
        while at > 0 && is_row(at - 1) {
            at -= 1;
        }
    }
    Some(here[at])
}

struct Give {
    walk: Walk,
    at: usize,
    target: usize,
    top: usize,
    scrolls: Vec<usize>,
    bounds: Rectangle,
}

impl<T: Send + 'static> Operation<T> for Give {
    fn traverse(&mut self, operate: &mut dyn FnMut(&mut dyn Operation<T>)) {
        let opened = self.walk.enter();
        operate(self);
        self.walk.leave(opened);
    }

    fn container(&mut self, id: Option<&Id>, _bounds: Rectangle) {
        self.walk.container(id);
    }

    fn scrollable(
        &mut self,
        _id: Option<&Id>,
        _bounds: Rectangle,
        _content: Rectangle,
        _translation: Vector,
        _state: &mut dyn Scrollable,
    ) {
        self.walk.scrollable();
    }

    fn focusable(&mut self, _id: Option<&Id>, _bounds: Rectangle, state: &mut dyn Focusable) {
        let inside = self.walk.layers.last().copied().unwrap_or(0) == self.top;
        if self.at == self.target {
            state.focus();
        } else if inside || state.is_focused() {
            state.unfocus();
        }
        self.at += 1;
    }

    fn finish(&self) -> Outcome<T> {
        Outcome::Chain(Box::new(Reveal {
            walk: Walk::default(),
            scrolls: self.scrolls.clone(),
            bounds: self.bounds,
        }))
    }
}

struct Reveal {
    walk: Walk,
    scrolls: Vec<usize>,
    bounds: Rectangle,
}

/// How far to scroll so that `start..end` shows within `from..to`.
fn shift(start: f32, end: f32, from: f32, to: f32) -> f32 {
    if start - MARGIN < from {
        start - MARGIN - from
    } else if end + MARGIN > to {
        (end + MARGIN - to).min(start - MARGIN - from)
    } else {
        0.0
    }
}

impl<T: Send + 'static> Operation<T> for Reveal {
    fn traverse(&mut self, operate: &mut dyn FnMut(&mut dyn Operation<T>)) {
        let opened = self.walk.enter();
        operate(self);
        self.walk.leave(opened);
    }

    fn container(&mut self, id: Option<&Id>, _bounds: Rectangle) {
        self.walk.container(id);
    }

    fn scrollable(
        &mut self,
        _id: Option<&Id>,
        bounds: Rectangle,
        content: Rectangle,
        translation: Vector,
        state: &mut dyn Scrollable,
    ) {
        self.walk.scrollable();
        if !self.scrolls.contains(&(self.walk.next_scroll + 1)) {
            return;
        }
        let (left, top) = (bounds.x + translation.x, bounds.y + translation.y);
        let target = self.bounds;
        let x = shift(target.x, target.x + target.width, left, left + bounds.width);
        let y = shift(target.y, target.y + target.height, top, top + bounds.height);
        if x != 0.0 || y != 0.0 {
            state.scroll_by(AbsoluteOffset { x, y }, bounds, content);
        }
    }
}
