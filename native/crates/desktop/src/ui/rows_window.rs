//! A column for lists that build only the rows in view. Each row has a key, so what a row's widgets remember (a
//! drag, a text field's focus) stays with it while the rows around it come and go.

use iced::advanced::layout::{self, Layout};
use iced::advanced::widget::tree::{self, Tree};
use iced::advanced::widget::{Operation, Widget};
use iced::advanced::{mouse, overlay, renderer, Clipboard, Shell};
use iced::{Element, Event, Length, Point, Rectangle, Renderer, Size, Theme, Vector};
use std::collections::HashMap;

pub struct RowsWindow<'a, M> {
    keys: Vec<u64>,
    /// The room left above each row for the rows that are not built.
    gaps: Vec<f32>,
    rows: Vec<Element<'a, M>>,
    tail: f32,
}

impl<M> Default for RowsWindow<'_, M> {
    fn default() -> Self {
        Self {
            keys: Vec::new(),
            gaps: Vec::new(),
            rows: Vec::new(),
            tail: 0.0,
        }
    }
}

impl<'a, M> RowsWindow<'a, M> {
    pub fn push(&mut self, key: u64, gap_above: f32, row: impl Into<Element<'a, M>>) {
        self.keys.push(key);
        self.gaps.push(gap_above);
        self.rows.push(row.into());
    }

    /// The room left below the last built row.
    pub fn tail(mut self, height: f32) -> Self {
        self.tail = height;
        self
    }

    pub fn is_empty(&self) -> bool {
        self.rows.is_empty()
    }
}

#[derive(Default)]
struct State {
    keys: Vec<u64>,
}

impl<'a, M: 'a> Widget<M, Theme, Renderer> for RowsWindow<'a, M> {
    fn tag(&self) -> tree::Tag {
        tree::Tag::of::<State>()
    }

    fn state(&self) -> tree::State {
        tree::State::new(State {
            keys: self.keys.clone(),
        })
    }

    fn children(&self) -> Vec<Tree> {
        self.rows.iter().map(Tree::new).collect()
    }

    fn diff(&self, tree: &mut Tree) {
        let state = tree.state.downcast_mut::<State>();
        let mut held: HashMap<u64, Tree> = state
            .keys
            .iter()
            .copied()
            .zip(std::mem::take(&mut tree.children))
            .collect();
        tree.children = self
            .keys
            .iter()
            .zip(&self.rows)
            .map(|(key, row)| match held.remove(key) {
                Some(mut kept) => {
                    kept.diff(row);
                    kept
                }
                None => Tree::new(row),
            })
            .collect();
        state.keys.clone_from(&self.keys);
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
        let mut y = 0.0;
        let nodes = self
            .rows
            .iter_mut()
            .zip(&mut tree.children)
            .zip(&self.gaps)
            .map(|((row, tree), gap)| {
                let node = row.as_widget_mut().layout(tree, renderer, &each);
                let node = node.move_to(Point::new(0.0, y + gap));
                y += gap + node.size().height;
                node
            })
            .collect();
        layout::Node::with_children(Size::new(width, y + self.tail), nodes)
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

impl<'a, M: 'a> From<RowsWindow<'a, M>> for Element<'a, M> {
    fn from(rows: RowsWindow<'a, M>) -> Self {
        Element::new(rows)
    }
}
