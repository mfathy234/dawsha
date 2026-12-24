//! A menu that floats over the page beside the control that opened it, and closes on an outside click.

use iced::advanced::layout::{self, Layout};
use iced::advanced::widget::{Operation, Tree};
use iced::advanced::{mouse, overlay, renderer, Clipboard, Shell, Widget};
use iced::widget::scrollable;
use iced::widget::scrollable::{Direction, Scrollbar};
use iced::{keyboard, touch, Element, Event, Length, Rectangle, Renderer, Size, Theme, Vector};

use super::tokens::{SP1, SP2};
use std::cell::Cell;
use std::rc::Rc;

/// `anchor`, with `menu` floating under it while there is one; `on_close` asks to take it away.
pub fn anchored<'a, M: Clone + 'a>(
    anchor: impl Into<Element<'a, M>>,
    menu: Option<Element<'a, M>>,
    on_close: M,
) -> Element<'a, M> {
    floating(anchor, menu, on_close, false)
}

/// [`anchored`] with the menu's start edge under the anchor's start edge, as a drop-down list hangs.
pub fn anchored_start<'a, M: Clone + 'a>(
    anchor: impl Into<Element<'a, M>>,
    menu: Option<Element<'a, M>>,
    on_close: M,
) -> Element<'a, M> {
    floating(anchor, menu, on_close, true)
}

fn floating<'a, M: Clone + 'a>(
    anchor: impl Into<Element<'a, M>>,
    menu: Option<Element<'a, M>>,
    on_close: M,
    start: bool,
) -> Element<'a, M> {
    let open = menu.is_some();
    let above = Rc::new(Cell::new(false));
    Element::new(Anchored {
        start,
        anchor: anchor.into(),
        menu: menu.map_or_else(
            || iced::widget::Space::new().into(),
            |menu| super::enter::hung(scrolling(menu), above.clone()).into(),
        ),
        above,
        open,
        on_close,
    })
}

/// The menu as it is while it fits; in a window too short for it, it scrolls.
fn scrolling<'a, M: 'a>(menu: Element<'a, M>) -> Element<'a, M> {
    let bar = Scrollbar::new().width(SP1).scroller_width(SP1);
    scrollable(menu)
        .width(Length::Shrink)
        .direction(Direction::Vertical(bar))
        .into()
}

struct Anchored<'a, M> {
    anchor: Element<'a, M>,
    menu: Element<'a, M>,
    open: bool,
    on_close: M,
    start: bool,
    above: Rc<Cell<bool>>,
}

impl<'a, M: Clone + 'a> Widget<M, Theme, Renderer> for Anchored<'a, M> {
    fn children(&self) -> Vec<Tree> {
        vec![Tree::new(&self.anchor), Tree::new(&self.menu)]
    }
    fn diff(&self, tree: &mut Tree) {
        tree.diff_children(&[&self.anchor, &self.menu]);
    }
    fn size(&self) -> Size<Length> {
        self.anchor.as_widget().size()
    }
    fn layout(
        &mut self,
        tree: &mut Tree,
        renderer: &Renderer,
        limits: &layout::Limits,
    ) -> layout::Node {
        self.anchor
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
        self.anchor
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
        self.anchor.as_widget_mut().update(
            &mut tree.children[0],
            event,
            layout,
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
        self.anchor.as_widget().draw(
            &tree.children[0],
            renderer,
            theme,
            style,
            layout,
            cursor,
            viewport,
        );
    }
    fn mouse_interaction(
        &self,
        tree: &Tree,
        layout: Layout<'_>,
        cursor: mouse::Cursor,
        viewport: &Rectangle,
        renderer: &Renderer,
    ) -> mouse::Interaction {
        self.anchor.as_widget().mouse_interaction(
            &tree.children[0],
            layout,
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
        if !self.open {
            return self.anchor.as_widget_mut().overlay(
                &mut tree.children[0],
                layout,
                renderer,
                viewport,
                translation,
            );
        }
        let anchor = layout.bounds() + translation;
        Some(overlay::Element::new(Box::new(Floating {
            menu: &mut self.menu,
            tree: &mut tree.children[1],
            anchor,
            start: self.start,
            above: &self.above,
            on_close: self.on_close.clone(),
        })))
    }
}

struct Floating<'a, 'b, M> {
    menu: &'b mut Element<'a, M>,
    tree: &'b mut Tree,
    anchor: Rectangle,
    start: bool,
    above: &'b Cell<bool>,
    on_close: M,
}

/// An anchor leaving less than this above and below it is a whole panel: its menu may lie over it.
const LEAST_ROOM: f32 = 160.0;

/// Where a menu of `menu` size goes without covering its anchor: under it, else above it, else beside it.
/// `None` when it has to shrink first.
pub fn place(anchor: Rectangle, menu: Size, window: Size, start: bool) -> Option<(f32, f32)> {
    let edge = if start {
        anchor.x
    } else {
        anchor.x + anchor.width - menu.width
    };
    let x = edge.min(window.width - menu.width - SP2).max(SP2);
    let below = anchor.y + anchor.height + SP1;
    if below + menu.height <= window.height {
        return Some((x, below));
    }
    let above = anchor.y - menu.height - SP1;
    if above >= 0.0 {
        return Some((x, above));
    }
    if menu.height > window.height {
        return None;
    }
    let before = anchor.x - menu.width - SP1;
    let after = anchor.x + anchor.width + SP1;
    let side = if before >= SP2 {
        before
    } else if after + menu.width <= window.width - SP2 {
        after
    } else {
        return None;
    };
    Some((side, anchor.y.min(window.height - menu.height).max(0.0)))
}

impl<M: Clone> overlay::Overlay<M, Theme, Renderer> for Floating<'_, '_, M> {
    fn layout(&mut self, renderer: &Renderer, bounds: Size) -> layout::Node {
        let limits = layout::Limits::new(Size::ZERO, bounds);
        let node = self
            .menu
            .as_widget_mut()
            .layout(self.tree, renderer, &limits);
        if let Some((x, y)) = place(self.anchor, node.size(), bounds, self.start) {
            self.above.set(y < self.anchor.y);
            return node.move_to(iced::Point::new(x, y));
        }
        let above = self.anchor.y - SP1;
        let below = bounds.height - self.anchor.y - self.anchor.height - SP1;
        let room = above.max(below);
        let room = if room < LEAST_ROOM {
            bounds.height
        } else {
            room
        };
        let limits = layout::Limits::new(Size::ZERO, Size::new(bounds.width, room));
        let node = self
            .menu
            .as_widget_mut()
            .layout(self.tree, renderer, &limits);
        let size = node.size();
        let (x, y) = place(self.anchor, size, bounds, self.start).unwrap_or_else(|| {
            let x = (self.anchor.x + self.anchor.width - size.width)
                .min(bounds.width - size.width - SP2)
                .max(SP2);
            let y = (self.anchor.y - size.height - SP1)
                .min(bounds.height - size.height)
                .max(0.0);
            (x, y)
        });
        self.above.set(y < self.anchor.y);
        node.move_to(iced::Point::new(x, y))
    }
    fn draw(
        &self,
        renderer: &mut Renderer,
        theme: &Theme,
        style: &renderer::Style,
        layout: Layout<'_>,
        cursor: mouse::Cursor,
    ) {
        self.menu.as_widget().draw(
            self.tree,
            renderer,
            theme,
            style,
            layout,
            cursor,
            &layout.bounds(),
        );
    }
    fn operate(&mut self, layout: Layout<'_>, renderer: &Renderer, operation: &mut dyn Operation) {
        self.menu
            .as_widget_mut()
            .operate(self.tree, layout, renderer, operation);
    }
    fn update(
        &mut self,
        event: &Event,
        layout: Layout<'_>,
        cursor: mouse::Cursor,
        renderer: &Renderer,
        clipboard: &mut dyn Clipboard,
        shell: &mut Shell<'_, M>,
    ) {
        let outside_press = matches!(
            event,
            Event::Mouse(mouse::Event::ButtonPressed(_))
                | Event::Touch(touch::Event::FingerPressed { .. })
        ) && !cursor.is_over(layout.bounds());
        if outside_press || is_escape(event) {
            shell.publish(self.on_close.clone());
            shell.capture_event();
            return;
        }
        self.menu.as_widget_mut().update(
            self.tree,
            event,
            layout,
            cursor,
            renderer,
            clipboard,
            shell,
            &layout.bounds(),
        );
    }
    fn mouse_interaction(
        &self,
        layout: Layout<'_>,
        cursor: mouse::Cursor,
        renderer: &Renderer,
    ) -> mouse::Interaction {
        let inner = self.menu.as_widget().mouse_interaction(
            self.tree,
            layout,
            cursor,
            &layout.bounds(),
            renderer,
        );
        // Over the menu the page below must not react to the pointer.
        if inner == mouse::Interaction::None && cursor.is_over(layout.bounds()) {
            mouse::Interaction::Idle
        } else {
            inner
        }
    }
}

/// Whether this is a press of the Escape key.
pub(super) fn is_escape(event: &Event) -> bool {
    matches!(
        event,
        Event::Keyboard(keyboard::Event::KeyPressed {
            key: keyboard::Key::Named(keyboard::key::Named::Escape),
            ..
        })
    )
}
