//! A column whose keyed children slide to their new place when the order changes, instead of jumping. It asks for
//! frames only while something moves, and not at all with reduced motion.

use super::motion;
use iced::advanced::layout::{self, Layout};
use iced::advanced::widget::tree::{self, Tree};
use iced::advanced::widget::{Operation, Widget};
use iced::advanced::{mouse, overlay, renderer, Clipboard, Shell};
use iced::{
    touch, window, Element, Event, Length, Point, Rectangle, Renderer, Size, Theme, Vector,
};
use std::collections::HashMap;
use std::time::{Duration, Instant};

/// For this long after a row is sent on it stands too far from its place to be pressed.
const UNSETTLED: Duration = Duration::from_millis(180);

struct Glide<'a, M> {
    keys: Vec<u64>,
    items: Vec<Element<'a, M>>,
    gap: f32,
}

#[derive(Default)]
struct State {
    keys: Vec<u64>,
    /// Where each child stands, and how far from there it was drawn when it was sent on.
    places: HashMap<u64, (f32, f32, Option<Instant>)>,
}

/// The children in order, `gap` apart, each with the key that follows it when it moves.
pub fn glide<'a, M: 'a>(gap: f32, items: Vec<(u64, Element<'a, M>)>) -> Element<'a, M> {
    let (keys, items) = items.into_iter().unzip();
    Element::new(Glide { keys, items, gap })
}

fn offset(from: f32, since: Option<Instant>) -> f32 {
    since.filter(|_| !motion::reduced()).map_or(0.0, |since| {
        let t = motion::sprung(since, motion::travel(from));
        motion::between(from, 0.0, t)
    })
}

fn under_way(from: f32, since: Option<Instant>) -> bool {
    since.is_some_and(|since| motion::moving(since, motion::travel(from)))
}

/// Whether a press would reach something else than what is drawn under the pointer.
fn unsettled(from: f32, since: Option<Instant>) -> bool {
    under_way(from, since)
        && (since.is_some_and(|since| since.elapsed() < UNSETTLED)
            || offset(from, since).abs() > 3.0)
}

impl<M> Widget<M, Theme, Renderer> for Glide<'_, M> {
    fn tag(&self) -> tree::Tag {
        tree::Tag::of::<State>()
    }

    fn state(&self) -> tree::State {
        tree::State::new(State {
            keys: self.keys.clone(),
            places: HashMap::new(),
        })
    }

    fn children(&self) -> Vec<Tree> {
        self.items.iter().map(Tree::new).collect()
    }

    fn diff(&self, tree: &mut Tree) {
        let state = tree.state.downcast_mut::<State>();
        if state.keys != self.keys {
            super::keyed_rows::reorder(&mut tree.children, &state.keys, &self.keys);
            state.keys.clone_from(&self.keys);
        }
        tree.diff_children(&self.items);
    }

    fn size(&self) -> Size<Length> {
        Size::new(Length::Fill, Length::Shrink)
    }

    fn layout(
        &mut self,
        tree: &mut Tree,
        renderer: &Renderer,
        limits: &layout::Limits,
    ) -> layout::Node {
        let width = limits.max().width;
        let free = layout::Limits::new(Size::ZERO, Size::new(width, f32::INFINITY));
        let state = tree.state.downcast_mut::<State>();
        let mut y = 0.0;
        let mut nodes = Vec::with_capacity(self.items.len());
        let mut places = HashMap::with_capacity(self.items.len());
        for ((item, tree), key) in self
            .items
            .iter_mut()
            .zip(&mut tree.children)
            .zip(&self.keys)
        {
            let node = item.as_widget_mut().layout(tree, renderer, &free);
            if !nodes.is_empty() {
                y += self.gap;
            }
            let place = match state.places.get(key) {
                Some(&(was, from, since)) if (was - y).abs() > 0.5 => {
                    let now = (!motion::reduced()).then(Instant::now);
                    (y, was + offset(from, since) - y, now)
                }
                Some(&held) => held,
                None => (y, 0.0, None),
            };
            places.insert(*key, place);
            let height = node.size().height;
            nodes.push(node.move_to(Point::new(0.0, y)));
            y += height;
        }
        state.places = places;
        layout::Node::with_children(Size::new(width, y), nodes)
    }

    fn operate(
        &mut self,
        tree: &mut Tree,
        layout: Layout<'_>,
        renderer: &Renderer,
        operation: &mut dyn Operation,
    ) {
        let items = self.items.iter_mut().zip(&mut tree.children);
        for ((item, tree), place) in items.zip(layout.children()) {
            item.as_widget_mut()
                .operate(tree, place, renderer, operation);
        }
    }

    fn update(
        &mut self,
        tree: &mut Tree,
        event: &Event,
        layout: Layout<'_>,
        cursor: mouse::Cursor,
        renderer: &Renderer,
        clipboard: &mut dyn Clipboard,
        shell: &mut Shell<'_, M>,
        viewport: &Rectangle,
    ) {
        let state = tree.state.downcast_ref::<State>();
        let moving = state
            .places
            .values()
            .any(|&(_, from, since)| under_way(from, since));
        if moving {
            match event {
                Event::Window(window::Event::RedrawRequested(_)) => shell.request_redraw(),
                // What is drawn under the pointer is not yet what a press would reach, and that can be an Allow.
                Event::Mouse(mouse::Event::ButtonPressed(_))
                | Event::Touch(touch::Event::FingerPressed { .. })
                    if state
                        .places
                        .values()
                        .any(|&(_, from, since)| unsettled(from, since)) =>
                {
                    return
                }
                _ => {}
            }
        }
        let items = self.items.iter_mut().zip(&mut tree.children);
        for ((item, tree), place) in items.zip(layout.children()) {
            item.as_widget_mut().update(
                tree, event, place, cursor, renderer, clipboard, shell, viewport,
            );
        }
    }

    fn mouse_interaction(
        &self,
        tree: &Tree,
        layout: Layout<'_>,
        cursor: mouse::Cursor,
        viewport: &Rectangle,
        renderer: &Renderer,
    ) -> mouse::Interaction {
        self.items
            .iter()
            .zip(&tree.children)
            .zip(layout.children())
            .map(|((item, tree), place)| {
                item.as_widget()
                    .mouse_interaction(tree, place, cursor, viewport, renderer)
            })
            .max()
            .unwrap_or_default()
    }

    fn draw(
        &self,
        tree: &Tree,
        renderer: &mut Renderer,
        theme: &Theme,
        style: &renderer::Style,
        layout: Layout<'_>,
        cursor: mouse::Cursor,
        viewport: &Rectangle,
    ) {
        use iced::advanced::Renderer as _;
        let state = tree.state.downcast_ref::<State>();
        let items = self.items.iter().zip(&tree.children).zip(&self.keys);
        for (((item, tree), key), place) in items.zip(layout.children()) {
            let shift = state
                .places
                .get(key)
                .map_or(0.0, |&(_, from, since)| offset(from, since));
            let draw = |renderer: &mut Renderer, viewport: &Rectangle| {
                item.as_widget()
                    .draw(tree, renderer, theme, style, place, cursor, viewport);
            };
            if shift.abs() < 0.5 {
                draw(renderer, viewport);
            } else {
                let moved = *viewport - Vector::new(0.0, shift);
                renderer.with_translation(Vector::new(0.0, shift), |renderer| {
                    draw(renderer, &moved);
                });
            }
        }
    }

    fn overlay<'b>(
        &'b mut self,
        tree: &'b mut Tree,
        layout: Layout<'b>,
        renderer: &Renderer,
        viewport: &Rectangle,
        translation: Vector,
    ) -> Option<overlay::Element<'b, M, Theme, Renderer>> {
        let overlays: Vec<_> = self
            .items
            .iter_mut()
            .zip(&mut tree.children)
            .zip(layout.children())
            .filter_map(|((item, tree), place)| {
                item.as_widget_mut()
                    .overlay(tree, place, renderer, viewport, translation)
            })
            .collect();
        (!overlays.is_empty()).then(|| overlay::Group::with_children(overlays).overlay())
    }
}
