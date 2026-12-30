//! The pointer over a scrolled thread of [`super::select_text`] blocks: press, double and triple click, shift,
//! drag with scrolling at the edges, links and the right button.

use super::select_find::Nearest;
use super::select_text::State as Block;
use super::thread_keep::Kept;
use crate::chat_select::{word, Pos, SelectMsg};
use iced::advanced::layout::{self, Layout};
use iced::advanced::widget::operation;
use iced::advanced::widget::tree::{self, Tree};
use iced::advanced::widget::{Id, Operation, Widget};
use iced::advanced::{mouse, overlay, renderer, Clipboard, Shell};
use iced::{
    keyboard, window, Element, Event, Length, Point, Rectangle, Renderer, Size, Theme, Vector,
};

type Report<'a, M> = Box<dyn Fn(SelectMsg) -> M + 'a>;

/// How far the pointer moves before a press is a drag.
const DRAG: f32 = 4.0;
/// What the right-click menu takes.
const MENU_ROOM: Size = Size::new(172.0, 44.0);

pub struct SelectArea<'a, M> {
    content: Element<'a, M>,
    scroller: Id,
    /// The thread has a selection or the keys, which a press elsewhere takes away.
    holds: bool,
    report: Report<'a, M>,
    /// The thread builds only the rows near the screen, and is settled before each draw.
    keep: Option<Kept>,
}

pub fn select_area<'a, M: Clone + Send + 'static>(
    content: impl Into<Element<'a, M>>,
    scroller: Id,
    holds: bool,
    report: impl Fn(SelectMsg) -> M + 'a,
) -> Element<'a, M> {
    Element::new(SelectArea {
        content: content.into(),
        scroller,
        holds,
        report: Box::new(report),
        keep: None,
    })
}

/// The same area over a list of [`super::thread_window::ThreadRows`], which keeps its place by `keep`.
pub fn select_area_kept<'a, M: Clone + Send + 'static>(
    content: impl Into<Element<'a, M>>,
    scroller: Id,
    holds: bool,
    keep: Kept,
    report: impl Fn(SelectMsg) -> M + 'a,
) -> Element<'a, M> {
    Element::new(SelectArea {
        content: content.into(),
        scroller,
        holds,
        report: Box::new(report),
        keep: Some(keep),
    })
}

#[derive(Default)]
struct State {
    modifiers: keyboard::Modifiers,
    last: Option<mouse::Click>,
    drag: Option<Drag>,
}

struct Drag {
    from: Point,
    moved: bool,
    /// A link pressed, opened if the pointer does not move off it.
    link: Option<(usize, usize)>,
}

/// A press's two ends and the link under it.
type Hit = (Pos, Pos, Option<(usize, usize)>);

impl<'a, M: Clone + Send + 'static> SelectArea<'a, M> {
    fn nearest<T: Send>(
        &mut self,
        tree: &mut Tree,
        layout: Layout<'_>,
        renderer: &Renderer,
        point: Point,
        ask: impl FnMut(&mut dyn std::any::Any, Point) -> Option<T> + Send,
    ) -> Option<T> {
        let mut operation = Nearest::new(point, ask, layout.bounds());
        self.content.as_widget_mut().operate(
            &mut tree.children[0],
            layout,
            renderer,
            &mut operation,
        );
        operation.found()
    }

    /// The character, word or block at a point, by how many times it was clicked.
    fn hit(
        &mut self,
        tree: &mut Tree,
        layout: Layout<'_>,
        renderer: &Renderer,
        point: Point,
        kind: mouse::click::Kind,
    ) -> Option<Hit> {
        self.nearest(tree, layout, renderer, point, move |state, inside| {
            let block = state.downcast_ref::<Block<M>>()?;
            let mine = block.mine?;
            let at = block.index(inside);
            let (from, to) = match kind {
                mouse::click::Kind::Single => (at, at),
                mouse::click::Kind::Double => word(&block.text, at),
                mouse::click::Kind::Triple => (0, block.text.len()),
            };
            let pos = |at| Pos {
                row: mine.row,
                part: mine.part,
                at,
            };
            let link = block.link(inside).map(|_| (mine.row, mine.part));
            Some((pos(from), pos(to), link))
        })
    }

    fn open_link(
        &mut self,
        tree: &mut Tree,
        layout: Layout<'_>,
        renderer: &Renderer,
        point: Point,
        pressed: (usize, usize),
    ) -> Option<M> {
        self.nearest(tree, layout, renderer, point, move |state, inside| {
            let block = state.downcast_ref::<Block<M>>()?;
            let mine = block.mine?;
            Some(
                block
                    .link(inside)
                    .filter(|_| (mine.row, mine.part) == pressed),
            )
        })
        .flatten()
    }

    fn drag_to(
        &mut self,
        tree: &mut Tree,
        layout: Layout<'_>,
        renderer: &Renderer,
        point: Point,
        shell: &mut Shell<'_, M>,
    ) {
        let single = mouse::click::Kind::Single;
        if let Some((at, ..)) = self.hit(tree, layout, renderer, point, single) {
            shell.publish((self.report)(SelectMsg::Drag { to: at, at: point }));
        }
    }

    fn pressed(
        &mut self,
        tree: &mut Tree,
        layout: Layout<'_>,
        renderer: &Renderer,
        cursor: mouse::Cursor,
        shell: &mut Shell<'_, M>,
    ) {
        let bounds = layout.bounds();
        let over = cursor.position_over(bounds);
        // Taking hold of the scroll bar keeps the selection.
        if over.is_some_and(|at| at.x > bounds.x + bounds.width - super::layout::LIST_BAR_ROOM) {
            return;
        }
        let Some(point) = over.filter(|_| !shell.is_event_captured()) else {
            if self.holds {
                shell.publish((self.report)(SelectMsg::Outside));
            }
            return;
        };
        let state = tree.state.downcast_mut::<State>();
        let click = mouse::Click::new(point, mouse::Button::Left, state.last);
        let shift = state.modifiers.shift();
        state.last = Some(click);
        let Some((from, to, link)) = self.hit(tree, layout, renderer, point, click.kind()) else {
            return;
        };
        let single = click.kind() == mouse::click::Kind::Single;
        tree.state.downcast_mut::<State>().drag = Some(Drag {
            from: point,
            moved: false,
            link: link.filter(|_| single && !shift),
        });
        shell.publish((self.report)(SelectMsg::Press {
            from,
            to,
            shift,
            at: point,
        }));
    }

    fn pointer(
        &mut self,
        tree: &mut Tree,
        event: &Event,
        layout: Layout<'_>,
        cursor: mouse::Cursor,
        renderer: &Renderer,
        shell: &mut Shell<'_, M>,
    ) {
        let bounds = layout.bounds();
        match event {
            Event::Keyboard(keyboard::Event::ModifiersChanged(modifiers)) => {
                tree.state.downcast_mut::<State>().modifiers = *modifiers;
            }
            Event::Mouse(mouse::Event::ButtonPressed(mouse::Button::Left)) => {
                self.pressed(tree, layout, renderer, cursor, shell);
            }
            Event::Mouse(mouse::Event::ButtonPressed(mouse::Button::Right)) => {
                if let Some(at) = cursor.position_in(bounds) {
                    // The menu stays inside the thread.
                    let at = Point::new(
                        at.x.min(bounds.width - MENU_ROOM.width).max(0.0),
                        at.y.min(bounds.height - MENU_ROOM.height).max(0.0),
                    );
                    shell.publish((self.report)(SelectMsg::Menu(at)));
                }
            }
            Event::Mouse(mouse::Event::CursorMoved { position }) => {
                let state = tree.state.downcast_mut::<State>();
                let Some(drag) = state.drag.as_mut() else {
                    return;
                };
                drag.moved |= drag.from.distance(*position) > DRAG;
                if drag.moved {
                    self.drag_to(tree, layout, renderer, *position, shell);
                    shell.request_redraw();
                }
            }
            Event::Mouse(mouse::Event::ButtonReleased(mouse::Button::Left)) => {
                let drag = tree.state.downcast_mut::<State>().drag.take();
                let link = drag.filter(|drag| !drag.moved).and_then(|drag| drag.link);
                if let (Some(pressed), Some(point)) = (link, cursor.position_over(bounds)) {
                    if let Some(message) = self.open_link(tree, layout, renderer, point, pressed) {
                        shell.publish(message);
                    }
                }
            }
            Event::Window(window::Event::RedrawRequested(_)) => {
                self.scroll_at_edge(tree, layout, cursor, renderer, shell);
            }
            _ => {}
        }
    }

    /// While a drag stands above or below the thread, scrolls by how far it is past the edge.
    fn scroll_at_edge(
        &mut self,
        tree: &mut Tree,
        layout: Layout<'_>,
        cursor: mouse::Cursor,
        renderer: &Renderer,
        shell: &mut Shell<'_, M>,
    ) {
        let dragging = tree.state.downcast_ref::<State>().drag.as_ref();
        let Some(point) = cursor
            .land()
            .position()
            .filter(|_| dragging.is_some_and(|drag| drag.moved))
        else {
            return;
        };
        let bounds = layout.bounds();
        let past = (point.y - bounds.y).min(0.0) + (point.y - bounds.y - bounds.height).max(0.0);
        if past == 0.0 {
            return;
        }
        let by = operation::scrollable::AbsoluteOffset {
            x: 0.0,
            y: past.clamp(-160.0, 160.0) / 4.0,
        };
        let mut scroll = operation::scrollable::scroll_by::<()>(self.scroller.clone(), by);
        self.content
            .as_widget_mut()
            .operate(&mut tree.children[0], layout, renderer, &mut scroll);
        self.drag_to(tree, layout, renderer, point, shell);
        shell.request_redraw();
    }
}

impl<M: Clone + Send + 'static> Widget<M, Theme, Renderer> for SelectArea<'_, M> {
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
        tree.diff_children(std::slice::from_ref(&self.content));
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
        self.content
            .as_widget_mut()
            .layout(&mut tree.children[0], renderer, limits)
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
        // Before the list reports where it is, so it reports where it was put.
        if let (Some(keep), Event::Window(window::Event::RedrawRequested(_))) = (&self.keep, event)
        {
            let mut settle = keep.settle(self.scroller.clone());
            let settle: &mut dyn Operation = &mut settle;
            self.content
                .as_widget_mut()
                .operate(&mut tree.children[0], layout, renderer, settle);
        }
        self.content.as_widget_mut().update(
            &mut tree.children[0],
            event,
            layout,
            cursor,
            renderer,
            clipboard,
            shell,
            viewport,
        );
        self.pointer(tree, event, layout, cursor, renderer, shell);
    }

    fn mouse_interaction(
        &self,
        tree: &Tree,
        layout: Layout<'_>,
        cursor: mouse::Cursor,
        viewport: &Rectangle,
        renderer: &Renderer,
    ) -> mouse::Interaction {
        self.content.as_widget().mouse_interaction(
            &tree.children[0],
            layout,
            cursor,
            viewport,
            renderer,
        )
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
        self.content.as_widget().draw(
            &tree.children[0],
            renderer,
            theme,
            style,
            layout,
            cursor,
            viewport,
        );
    }

    fn overlay<'b>(
        &'b mut self,
        tree: &'b mut Tree,
        layout: Layout<'b>,
        renderer: &Renderer,
        viewport: &Rectangle,
        translation: Vector,
    ) -> Option<overlay::Element<'b, M, Theme, Renderer>> {
        self.content.as_widget_mut().overlay(
            &mut tree.children[0],
            layout,
            renderer,
            viewport,
            translation,
        )
    }
}
