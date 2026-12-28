//! A tool card or a folded text that opens and closes by its height, so what is below moves with it. Like
//! [`super::shift`] it is worked out from the moment of the press: built at any other time it is simply open.

use super::motion;
use iced::advanced::layout::{self, Layout};
use iced::advanced::widget::tree::{self, Tree};
use iced::advanced::widget::{Operation, Widget};
use iced::advanced::{mouse, overlay, renderer, Clipboard, Shell};
use iced::{window, Element, Event, Length, Rectangle, Renderer, Size, Theme, Vector};
use std::time::Instant;

/// Closing is shorter than opening.
const CLOSING: std::time::Duration = std::time::Duration::from_millis(160);

pub struct Fold<'a, M> {
    /// The open content, then what stays when it is closed.
    parts: Vec<Element<'a, M>>,
    since: Option<Instant>,
    open: bool,
    /// Opens by its width instead.
    across: bool,
    time: std::time::Duration,
}

/// `content`, opening or (not `open`) closing since `since`. Closed, it is as tall as `rest`, which is only
/// measured, or nothing.
pub fn fold<'a, M: 'a>(
    content: impl Into<Element<'a, M>>,
    rest: Option<Element<'a, M>>,
    since: Option<Instant>,
    open: bool,
) -> Element<'a, M> {
    let mut parts = vec![content.into()];
    parts.extend(rest);
    Element::new(Fold {
        parts,
        since,
        open,
        across: false,
        time: motion::FOLD,
    })
}

/// [`fold`] for a panel that changes its height.
pub fn fold_panel<'a, M: 'a>(
    content: impl Into<Element<'a, M>>,
    since: Option<Instant>,
) -> Element<'a, M> {
    Element::new(Fold {
        parts: vec![content.into()],
        since,
        open: true,
        across: false,
        time: motion::PANEL,
    })
}

/// [`fold`] sideways: `content` widens into a row, or (not `open`) narrows out of it.
pub fn fold_across<'a, M: 'a>(
    content: impl Into<Element<'a, M>>,
    since: Option<Instant>,
    open: bool,
) -> Element<'a, M> {
    Element::new(Fold {
        parts: vec![content.into()],
        since,
        open,
        across: true,
        time: motion::PILL,
    })
}

/// Whether the last layout stopped part of the way, so another one is due.
#[derive(Default)]
struct State {
    part: bool,
}

impl<'a, M: 'a> Widget<M, Theme, Renderer> for Fold<'a, M> {
    fn tag(&self) -> tree::Tag {
        tree::Tag::of::<State>()
    }
    fn state(&self) -> tree::State {
        tree::State::new(State::default())
    }
    fn children(&self) -> Vec<Tree> {
        self.parts.iter().map(Tree::new).collect()
    }
    fn diff(&self, tree: &mut Tree) {
        tree.diff_children(&self.parts);
    }
    fn size(&self) -> Size<Length> {
        Size::new(self.parts[0].as_widget().size().width, Length::Shrink)
    }
    fn layout(
        &mut self,
        tree: &mut Tree,
        renderer: &Renderer,
        limits: &layout::Limits,
    ) -> layout::Node {
        let mut nodes: Vec<layout::Node> = self
            .parts
            .iter_mut()
            .zip(&mut tree.children)
            .map(|(part, tree)| part.as_widget_mut().layout(tree, renderer, limits))
            .collect();
        let rest = nodes.split_off(1).pop().map_or(0.0, |n| n.size().height);
        let full = nodes[0].size();
        let moved = self.since.map_or(1.0, |since| {
            let time = if self.open { self.time } else { CLOSING };
            motion::settled(since, time)
        });
        let share = if self.open { moved } else { 1.0 - moved };
        tree.state.downcast_mut::<State>().part = moved < 1.0;
        let size = if self.across {
            Size::new(full.width * share, full.height)
        } else {
            Size::new(full.width, rest + (full.height - rest).max(0.0) * share)
        };
        layout::Node::with_children(size, nodes)
    }
    fn operate(
        &mut self,
        tree: &mut Tree,
        layout: Layout<'_>,
        renderer: &Renderer,
        operation: &mut dyn Operation,
    ) {
        self.parts[0].as_widget_mut().operate(
            &mut tree.children[0],
            layout.children().next().unwrap(),
            renderer,
            operation,
        );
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
        if matches!(event, Event::Window(window::Event::RedrawRequested(_)))
            && tree.state.downcast_ref::<State>().part
        {
            shell.invalidate_layout();
            shell.request_redraw();
        }
        let cursor = if cursor.is_over(layout.bounds()) {
            cursor
        } else {
            mouse::Cursor::Unavailable
        };
        self.parts[0].as_widget_mut().update(
            &mut tree.children[0],
            event,
            layout.children().next().unwrap(),
            cursor,
            renderer,
            clipboard,
            shell,
            viewport,
        );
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
        let bounds = layout.bounds();
        let child = layout.children().next().unwrap();
        let Some(seen) = bounds.intersection(viewport) else {
            return;
        };
        let draw = |renderer: &mut Renderer, viewport: &Rectangle| {
            self.parts[0].as_widget().draw(
                &tree.children[0],
                renderer,
                theme,
                style,
                child,
                cursor,
                viewport,
            );
        };
        let whole = child.bounds();
        if bounds.height < whole.height || bounds.width < whole.width {
            renderer.with_layer(seen, |renderer| draw(renderer, &seen));
        } else {
            draw(renderer, viewport);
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
        if !cursor.is_over(layout.bounds()) {
            return mouse::Interaction::None;
        }
        self.parts[0].as_widget().mouse_interaction(
            &tree.children[0],
            layout.children().next().unwrap(),
            cursor,
            viewport,
            renderer,
        )
    }
    fn overlay<'b>(
        &'b mut self,
        tree: &'b mut Tree,
        layout: Layout<'b>,
        renderer: &Renderer,
        viewport: &Rectangle,
        translation: Vector,
    ) -> Option<overlay::Element<'b, M, Theme, Renderer>> {
        self.parts[0].as_widget_mut().overlay(
            &mut tree.children[0],
            layout.children().next().unwrap(),
            renderer,
            viewport,
            translation,
        )
    }
}
