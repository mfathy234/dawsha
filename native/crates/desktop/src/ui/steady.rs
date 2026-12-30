//! A page that stays under the hand: when a press makes something above it longer or shorter, the page scrolls by as
//! much, so that the part that was pressed does not move.

use iced::advanced::layout::{self, Layout};
use iced::advanced::widget::operation::scrollable::AbsoluteOffset;
use iced::advanced::widget::operation::{Operation, Outcome, Scrollable};
use iced::advanced::widget::{tree, Tree};
use iced::advanced::{mouse, overlay, renderer, Clipboard, Shell, Widget};
use iced::widget::Id;
use iced::{keyboard, window, Element, Event, Length, Rectangle, Renderer, Size, Theme, Vector};
use std::time::{Duration, Instant};

/// How long after a press a change of the page still counts as its doing.
const DOING: Duration = Duration::from_millis(1200);

/// Holds the scroll area `scroll` inside `content` steady. Its parts are the outermost containers that have an id.
pub fn steady<'a, M: 'a>(scroll: Id, content: impl Into<Element<'a, M>>) -> Element<'a, M> {
    Element::new(Steady {
        scroll,
        content: content.into(),
    })
}

struct Steady<'a, M> {
    scroll: Id,
    content: Element<'a, M>,
}

/// The part that was pressed: how far down the page it begins, and how far the page is scrolled.
struct Held {
    part: Id,
    top: f32,
    scrolled: f32,
    at: Instant,
}

#[derive(Default)]
struct State(Option<Held>);

/// Where the parts of the page are, from its top.
struct Parts<'a> {
    scroll: &'a Id,
    view: Option<(Rectangle, f32)>,
    found: Vec<(Id, Rectangle)>,
}

impl Operation for Parts<'_> {
    fn traverse(&mut self, operate: &mut dyn FnMut(&mut dyn Operation)) {
        operate(self);
    }

    fn container(&mut self, id: Option<&Id>, bounds: Rectangle) {
        if let Some((id, (view, _))) = id.zip(self.view) {
            let bounds = bounds - Vector::new(view.x, view.y);
            self.found.push((id.clone(), bounds));
        }
    }

    fn scrollable(
        &mut self,
        id: Option<&Id>,
        bounds: Rectangle,
        _content: Rectangle,
        translation: Vector,
        _state: &mut dyn Scrollable,
    ) {
        if id == Some(self.scroll) {
            self.view = Some((bounds, translation.y));
        }
    }

    fn finish(&self) -> Outcome<()> {
        Outcome::None
    }
}

struct Go<'a>(&'a Id, f32);

impl Operation for Go<'_> {
    fn traverse(&mut self, operate: &mut dyn FnMut(&mut dyn Operation)) {
        operate(self);
    }

    fn scrollable(
        &mut self,
        id: Option<&Id>,
        _bounds: Rectangle,
        _content: Rectangle,
        _translation: Vector,
        state: &mut dyn Scrollable,
    ) {
        if id == Some(self.0) {
            state.scroll_to(AbsoluteOffset {
                x: None,
                y: Some(self.1),
            });
        }
    }
}

impl<M> Steady<'_, M> {
    fn parts(&mut self, tree: &mut Tree, layout: Layout<'_>, renderer: &Renderer) -> Parts<'_> {
        let mut parts = Parts {
            scroll: &self.scroll,
            view: None,
            found: Vec::new(),
        };
        self.content
            .as_widget_mut()
            .operate(tree, layout, renderer, &mut parts);
        parts
    }

    /// The part at `y` of the window, or the one in the middle.
    fn hold(
        &mut self,
        tree: &mut Tree,
        layout: Layout<'_>,
        renderer: &Renderer,
        y: Option<f32>,
    ) -> Option<Held> {
        let parts = self.parts(tree, layout, renderer);
        let (view, scrolled) = parts.view?;
        let y = y.unwrap_or(view.center_y()) - view.y + scrolled;
        let mut found = parts.found.into_iter();
        let (part, bounds) = found.find(|(_, at)| (at.y..at.y + at.height).contains(&y))?;
        Some(Held {
            part,
            top: bounds.y,
            scrolled,
            at: Instant::now(),
        })
    }
}

impl<M> Widget<M, Theme, Renderer> for Steady<'_, M> {
    fn tag(&self) -> tree::Tag {
        tree::Tag::of::<State>()
    }

    fn state(&self) -> tree::State {
        tree::State::new(State::default())
    }

    fn children(&self) -> Vec<Tree> {
        vec![Tree::new(&self.content)]
    }

    fn diff(&self, tree: &mut Tree) {
        tree.diff_children(&[&self.content]);
    }

    fn size(&self) -> Size<Length> {
        self.content.as_widget().size()
    }

    fn layout(
        &mut self,
        tree: &mut Tree,
        renderer: &Renderer,
        limits: &layout::Limits,
    ) -> layout::Node {
        let inner = &mut tree.children[0];
        let node = self.content.as_widget_mut().layout(inner, renderer, limits);
        let state = tree.state.downcast_mut::<State>();
        state.0.take_if(|held| held.at.elapsed() > DOING);
        if let Some(held) = &mut state.0 {
            let parts = self.parts(inner, Layout::new(&node), renderer);
            let now = parts.found.iter().find(|(id, _)| *id == held.part);
            let moved = now.map_or(0.0, |(_, bounds)| bounds.y - held.top);
            if moved.abs() > 0.5 {
                held.top += moved;
                held.scrolled = (held.scrolled + moved).max(0.0);
                let mut go = Go(&self.scroll, held.scrolled);
                self.content
                    .as_widget_mut()
                    .operate(inner, Layout::new(&node), renderer, &mut go);
            }
        }
        node
    }

    fn operate(
        &mut self,
        tree: &mut Tree,
        layout: Layout<'_>,
        renderer: &Renderer,
        operation: &mut dyn Operation,
    ) {
        self.content
            .as_widget_mut()
            .operate(&mut tree.children[0], layout, renderer, operation);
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
        let inner = &mut tree.children[0];
        let state = tree.state.downcast_mut::<State>();
        match event {
            // A slider or a switch acts when it is let go.
            Event::Mouse(
                mouse::Event::ButtonPressed(mouse::Button::Left)
                | mouse::Event::ButtonReleased(mouse::Button::Left),
            ) => {
                if let Some(at) = cursor.position_over(layout.bounds()) {
                    state.0 = self.hold(inner, layout, renderer, Some(at.y));
                }
            }
            Event::Keyboard(keyboard::Event::KeyPressed { .. }) => {
                state.0 = self.hold(inner, layout, renderer, None);
            }
            Event::Mouse(mouse::Event::WheelScrolled { .. }) => state.0 = None,
            // The page may have been scrolled to a setting since.
            Event::Window(window::Event::RedrawRequested(_)) => {
                if let Some(held) = &mut state.0 {
                    if let Some((_, scrolled)) = self.parts(inner, layout, renderer).view {
                        held.scrolled = scrolled;
                    }
                }
            }
            _ => {}
        }
        self.content.as_widget_mut().update(
            inner, event, layout, cursor, renderer, clipboard, shell, viewport,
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
        let inner = &tree.children[0];
        self.content
            .as_widget()
            .draw(inner, renderer, theme, style, layout, cursor, viewport);
    }

    fn mouse_interaction(
        &self,
        tree: &Tree,
        layout: Layout<'_>,
        cursor: mouse::Cursor,
        viewport: &Rectangle,
        renderer: &Renderer,
    ) -> mouse::Interaction {
        let inner = &tree.children[0];
        self.content
            .as_widget()
            .mouse_interaction(inner, layout, cursor, viewport, renderer)
    }

    fn overlay<'b>(
        &'b mut self,
        tree: &'b mut Tree,
        layout: Layout<'b>,
        renderer: &Renderer,
        viewport: &Rectangle,
        translation: Vector,
    ) -> Option<overlay::Element<'b, M, Theme, Renderer>> {
        let inner = &mut tree.children[0];
        self.content
            .as_widget_mut()
            .overlay(inner, layout, renderer, viewport, translation)
    }
}
