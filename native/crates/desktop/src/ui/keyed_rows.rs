//! A column of terminal rows whose widget state follows a row's content, so output that only moved keeps its shaped text.

use iced::advanced::layout::{self, Layout};
use iced::advanced::widget::tree::{self, Tree};
use iced::advanced::widget::{Operation, Widget};
use iced::advanced::{mouse, renderer, Clipboard, Shell};
use iced::{Element, Event, Length, Point, Rectangle, Renderer, Size, Theme};
use std::collections::{HashMap, VecDeque};
use std::hash::{DefaultHasher, Hash, Hasher};

pub struct KeyedRows<'a, M> {
    /// A hint only: each row's widget still compares its own words, looks and size before it keeps what it shaped.
    keys: Vec<u64>,
    rows: Vec<Element<'a, M>>,
    row_height: f32,
    /// The colour of the rule under every row, on Notebook.
    rule: Option<iced::Color>,
}

#[derive(Default)]
struct Keys(Vec<u64>);

pub fn key(line: &str) -> u64 {
    let mut hasher = DefaultHasher::new();
    line.hash(&mut hasher);
    hasher.finish()
}

pub fn keyed_rows<'a, M: 'a>(
    row_height: f32,
    rule: Option<iced::Color>,
    rows: impl Iterator<Item = (u64, Element<'a, M>)>,
) -> Element<'a, M> {
    let (keys, rows) = rows.unzip();
    Element::new(KeyedRows {
        keys,
        rows,
        row_height,
        rule,
    })
}

/// Puts the state of each row where its key now stands; a row with no match takes the one that stood at its place.
pub(super) fn reorder(states: &mut Vec<Tree>, old: &[u64], new: &[u64]) {
    let mut held: Vec<Option<Tree>> = states.drain(..).map(Some).collect();
    let mut places: HashMap<u64, VecDeque<usize>> = HashMap::new();
    for (at, key) in old.iter().enumerate() {
        places.entry(*key).or_default().push_back(at);
    }
    let mut next: Vec<Option<Tree>> = new
        .iter()
        .map(|key| {
            let at = places.get_mut(key)?.pop_front()?;
            held.get_mut(at)?.take()
        })
        .collect();
    for (at, slot) in next.iter_mut().enumerate() {
        if slot.is_none() {
            *slot = held.get_mut(at).and_then(Option::take);
        }
    }
    let mut spare = held.into_iter().flatten();
    states.extend(
        next.into_iter()
            .map(|slot| slot.or_else(|| spare.next()).unwrap_or_else(Tree::empty)),
    );
}

impl<M> Widget<M, Theme, Renderer> for KeyedRows<'_, M> {
    fn tag(&self) -> tree::Tag {
        tree::Tag::of::<Keys>()
    }

    fn state(&self) -> tree::State {
        tree::State::new(Keys(self.keys.clone()))
    }

    fn children(&self) -> Vec<Tree> {
        self.rows.iter().map(Tree::new).collect()
    }

    fn diff(&self, tree: &mut Tree) {
        let shaped = tree.state.downcast_mut::<Keys>();
        if shaped.0 != self.keys {
            reorder(&mut tree.children, &shaped.0, &self.keys);
            shaped.0.clone_from(&self.keys);
        }
        tree.diff_children(&self.rows);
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
        let limits = limits.width(Length::Fill).height(Length::Shrink);
        let room = limits.max();
        let mut size = Size::ZERO;
        let nodes = self
            .rows
            .iter_mut()
            .zip(&mut tree.children)
            .map(|(row, state)| {
                // The same room for every row that fits, so a row that moved is not measured anew.
                let left = (room.height - size.height).max(0.0);
                let height = if left >= self.row_height {
                    room.height
                } else {
                    left
                };
                let own = layout::Limits::new(Size::ZERO, Size::new(room.width, height));
                let node = row
                    .as_widget_mut()
                    .layout(state, renderer, &own)
                    .move_to(Point::new(0.0, size.height));
                size.width = size.width.max(node.size().width);
                size.height += node.size().height;
                node
            })
            .collect();
        layout::Node::with_children(limits.resolve(Length::Fill, Length::Shrink, size), nodes)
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
                .for_each(|((row, state), layout)| {
                    row.as_widget_mut()
                        .operate(state, layout, renderer, operation);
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
        for ((row, state), layout) in self
            .rows
            .iter_mut()
            .zip(&mut tree.children)
            .zip(layout.children())
        {
            row.as_widget_mut().update(
                state, event, layout, cursor, renderer, clipboard, shell, viewport,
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
            .map(|((row, state), layout)| {
                row.as_widget()
                    .mouse_interaction(state, layout, cursor, viewport, renderer)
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
        if !layout.bounds().intersects(viewport) {
            return;
        }
        if let Some(color) = self.rule {
            super::paper::rule_rows(
                renderer,
                *viewport,
                layout.bounds().y,
                self.row_height,
                color,
            );
        }
        for ((row, state), layout) in self
            .rows
            .iter()
            .zip(&tree.children)
            .zip(layout.children())
            .filter(|(_, layout)| layout.bounds().intersects(viewport))
        {
            row.as_widget()
                .draw(state, renderer, theme, style, layout, cursor, viewport);
        }
    }
}
