//! A thread's column that builds only the rows near the screen. Every row has a place and a height, measured when it
//! is built and remembered in [`Kept`] after; the rows that are not built leave their room empty. What a row's
//! widgets remember stays with the row while the rows around it come and go.

use super::thread_keep::{Kept, Slot, Stood};
use iced::advanced::layout::{self, Layout};
use iced::advanced::widget::tree::{self, Tree};
use iced::advanced::widget::{Operation, Widget};
use iced::advanced::{mouse, overlay, renderer, Clipboard, Shell};
use iced::{Element, Event, Length, Point, Rectangle, Renderer, Size, Theme, Vector};
use std::collections::HashMap;

pub struct ThreadRows<'a, M> {
    kept: Kept,
    slots: Vec<Slot>,
    /// The slot of each built row, rising.
    places: Vec<usize>,
    rows: Vec<Element<'a, M>>,
    /// The room above the first row and under the last.
    lead: f32,
    foot: f32,
}

impl<'a, M> ThreadRows<'a, M> {
    pub fn new(kept: Kept, slots: Vec<Slot>, (lead, foot): (f32, f32)) -> Self {
        Self {
            kept,
            slots,
            places: Vec::new(),
            rows: Vec::new(),
            lead,
            foot,
        }
    }

    /// The built row of slot `place`; rows are pushed in the order of their slots.
    pub fn push(&mut self, place: usize, row: impl Into<Element<'a, M>>) {
        self.places.push(place);
        self.rows.push(row.into());
    }

    fn ids(&self) -> Vec<u64> {
        let id = |place: &usize| self.slots.get(*place).map_or(0, |slot| slot.id);
        self.places.iter().map(id).collect()
    }
}

#[derive(Default)]
struct State {
    ids: Vec<u64>,
}

impl<'a, M: 'a> Widget<M, Theme, Renderer> for ThreadRows<'a, M> {
    fn tag(&self) -> tree::Tag {
        tree::Tag::of::<State>()
    }

    fn state(&self) -> tree::State {
        tree::State::new(State { ids: self.ids() })
    }

    fn children(&self) -> Vec<Tree> {
        self.rows.iter().map(Tree::new).collect()
    }

    fn diff(&self, tree: &mut Tree) {
        let ids = self.ids();
        let state = tree.state.downcast_mut::<State>();
        let mut held: HashMap<u64, Tree> = state
            .ids
            .iter()
            .copied()
            .zip(std::mem::take(&mut tree.children))
            .collect();
        tree.children = ids
            .iter()
            .zip(&self.rows)
            .map(|(id, row)| match held.remove(id) {
                Some(mut kept) => {
                    kept.diff(row);
                    kept
                }
                None => Tree::new(row),
            })
            .collect();
        state.ids = ids;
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
        let each = layout::Limits::new(Size::ZERO, Size::new(width, f32::INFINITY));
        let known = self.kept.heights(&self.slots);
        let mut nodes = Vec::with_capacity(self.rows.len());
        let mut built = self
            .places
            .iter()
            .zip(self.rows.iter_mut().zip(&mut tree.children))
            .peekable();
        let mut stood = Vec::with_capacity(self.slots.len());
        let mut y = self.lead;
        for (place, (slot, known)) in self.slots.iter().zip(known).enumerate() {
            y += slot.gap;
            let row = built.next_if(|(at, _)| **at == place);
            let is_built = row.is_some();
            let height = match row {
                Some((_, (row, tree))) => {
                    let node = row.as_widget_mut().layout(tree, renderer, &each);
                    let height = node.size().height;
                    nodes.push(node.move_to(Point::new(0.0, y)));
                    height
                }
                None => known,
            };
            stood.push(Stood {
                id: slot.id,
                top: y,
                height,
                built: is_built,
            });
            y += height;
        }
        self.kept.placed(&self.slots, stood);
        layout::Node::with_children(Size::new(width, y + self.foot), nodes)
    }

    fn operate(
        &mut self,
        tree: &mut Tree,
        layout: Layout<'_>,
        renderer: &Renderer,
        operation: &mut dyn Operation,
    ) {
        operation.container(None, layout.bounds());
        operation.traverse(&mut |operation| {
            self.rows
                .iter_mut()
                .zip(&mut tree.children)
                .zip(layout.children())
                .for_each(|((row, tree), layout)| {
                    row.as_widget_mut()
                        .operate(tree, layout, renderer, operation);
                });
        });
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
        for ((row, tree), layout) in self
            .rows
            .iter_mut()
            .zip(&mut tree.children)
            .zip(layout.children())
        {
            row.as_widget_mut().update(
                tree, event, layout, cursor, renderer, clipboard, shell, viewport,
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
        self.rows
            .iter()
            .zip(&tree.children)
            .zip(layout.children())
            .map(|((row, tree), layout)| {
                row.as_widget()
                    .mouse_interaction(tree, layout, cursor, viewport, renderer)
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
        for ((row, tree), layout) in self.rows.iter().zip(&tree.children).zip(layout.children()) {
            if layout.bounds().intersects(viewport) {
                row.as_widget()
                    .draw(tree, renderer, theme, style, layout, cursor, viewport);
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
        overlay::from_children(
            &mut self.rows,
            tree,
            layout,
            renderer,
            viewport,
            translation,
        )
    }
}

impl<'a, M: 'a> From<ThreadRows<'a, M>> for Element<'a, M> {
    fn from(rows: ThreadRows<'a, M>) -> Self {
        Element::new(rows)
    }
}
