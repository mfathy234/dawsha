//! A list that opens under the button it belongs to and closes on a press outside it.

use super::look::Look;
use super::tokens::*;
use iced::advanced::layout::{self, Layout};
use iced::advanced::widget::tree::{self, Tree};
use iced::advanced::widget::{Operation, Widget};
use iced::advanced::{mouse, overlay, renderer, Clipboard, Shell};
use iced::widget::{column, container, scrollable};
use iced::{keyboard, Element, Event, Length, Point, Rectangle, Renderer, Size, Theme, Vector};
use std::cell::Cell;
use std::rc::Rc;

/// The tallest a dropdown's list stands before it scrolls.
const MENU_MAX: f32 = 348.0;

/// The menu surface of a dropdown: `items`, `width` wide, scrolling when long or the window is short.
pub fn dropdown_panel<'a, M: 'a>(
    look: &Look,
    width: f32,
    items: Vec<Element<'a, M>>,
) -> Element<'a, M> {
    let look = *look;
    let list = scrollable(column(items).spacing(SP_H)).direction(scrollable::Direction::Vertical(
        scrollable::Scrollbar::new().width(6).scroller_width(6),
    ));
    container(list)
        .max_height(MENU_MAX)
        .width(Length::Fixed(width))
        .padding(SP1)
        .style(move |_| super::card::overlay_style(&look, R_POP))
        .into()
}

/// `anchor`, with `menu` floating under it while there is one.
pub struct Dropdown<'a, M> {
    anchor: Element<'a, M>,
    menu: Option<Element<'a, M>>,
    on_close: M,
    above: Rc<Cell<bool>>,
}

/// Hangs `menu` under `anchor`; a press outside it or Escape sends `on_close`.
pub fn dropdown<'a, M: Clone + 'a>(
    anchor: impl Into<Element<'a, M>>,
    menu: Option<Element<'a, M>>,
    on_close: M,
) -> Element<'a, M> {
    let above = Rc::new(Cell::new(false));
    let menu = menu.map(|menu| super::enter::hung(menu, above.clone()).into());
    Element::new(Dropdown {
        anchor: anchor.into(),
        menu,
        above,
        on_close,
    })
}

impl<M: Clone> Widget<M, Theme, Renderer> for Dropdown<'_, M> {
    fn size(&self) -> Size<Length> {
        self.anchor.as_widget().size()
    }

    fn tag(&self) -> tree::Tag {
        tree::Tag::stateless()
    }

    fn children(&self) -> Vec<Tree> {
        let mut children = vec![Tree::new(&self.anchor)];
        children.extend(self.menu.iter().map(Tree::new));
        children
    }

    fn diff(&self, tree: &mut Tree) {
        let mut all = vec![&self.anchor];
        all.extend(self.menu.iter());
        tree.diff_children(&all);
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

    fn overlay<'b>(
        &'b mut self,
        tree: &'b mut Tree,
        layout: Layout<'b>,
        renderer: &Renderer,
        viewport: &Rectangle,
        translation: Vector,
    ) -> Option<overlay::Element<'b, M, Theme, Renderer>> {
        let mut trees = tree.children.iter_mut();
        let anchor_tree = trees.next()?;
        match (self.menu.as_mut(), trees.next()) {
            (Some(menu), Some(menu_tree)) => Some(overlay::Element::new(Box::new(Floating {
                menu,
                tree: menu_tree,
                anchor: layout.bounds() + translation,
                above: &self.above,
                on_close: self.on_close.clone(),
            }))),
            _ => self.anchor.as_widget_mut().overlay(
                anchor_tree,
                layout,
                renderer,
                viewport,
                translation,
            ),
        }
    }
}

struct Floating<'a, 'b, M> {
    menu: &'b mut Element<'a, M>,
    tree: &'b mut Tree,
    anchor: Rectangle,
    above: &'b Cell<bool>,
    on_close: M,
}

impl<M: Clone> overlay::Overlay<M, Theme, Renderer> for Floating<'_, '_, M> {
    fn layout(&mut self, renderer: &Renderer, bounds: Size) -> layout::Node {
        let below = bounds.height - (self.anchor.y + self.anchor.height) - SP2;
        let above = self.anchor.y - SP2;
        let limits = layout::Limits::new(Size::ZERO, Size::new(bounds.width, below.max(above)));
        let node = self
            .menu
            .as_widget_mut()
            .layout(self.tree, renderer, &limits);
        let size = node.size();
        let y = if size.height <= below || below >= above {
            self.anchor.y + self.anchor.height + SP1
        } else {
            self.anchor.y - size.height - SP1
        };
        // Without room to the right it ends where its button ends, not at the window's edge.
        let x = if self.anchor.x + size.width + SP2 <= bounds.width {
            self.anchor.x
        } else {
            (self.anchor.x + self.anchor.width - size.width).min(bounds.width - size.width - SP2)
        };
        let x = x.max(SP2);
        self.above.set(y < self.anchor.y);
        node.move_to(Point::new(x, y.max(SP1)))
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
        let viewport = layout.bounds();
        self.menu.as_widget_mut().update(
            self.tree, event, layout, cursor, renderer, clipboard, shell, &viewport,
        );
        let outside = matches!(event, Event::Mouse(mouse::Event::ButtonPressed(_)))
            && !cursor.is_over(layout.bounds());
        let escape = matches!(
            event,
            Event::Keyboard(keyboard::Event::KeyPressed {
                key: keyboard::Key::Named(keyboard::key::Named::Escape),
                ..
            })
        );
        if outside || escape {
            shell.publish(self.on_close.clone());
            shell.capture_event();
        }
    }

    fn mouse_interaction(
        &self,
        layout: Layout<'_>,
        cursor: mouse::Cursor,
        renderer: &Renderer,
    ) -> mouse::Interaction {
        let viewport = layout.bounds();
        let inner = self
            .menu
            .as_widget()
            .mouse_interaction(self.tree, layout, cursor, &viewport, renderer);
        if inner == mouse::Interaction::default() && cursor.is_over(layout.bounds()) {
            mouse::Interaction::Idle
        } else {
            inner
        }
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
}

/// A closed picker that keeps its own width while its list opens `menu_width` wide.
pub(crate) fn wide_menu<'a, M: 'a>(
    closed: impl Into<Element<'a, M>>,
    menu_width: f32,
) -> Element<'a, M> {
    Element::new(WideMenu {
        closed: closed.into(),
        menu_width,
        wide: layout::Node::default(),
    })
}

struct WideMenu<'a, M> {
    closed: Element<'a, M>,
    menu_width: f32,
    /// The closed picker's bounds widened, which the list takes its width from.
    wide: layout::Node,
}

impl<M> Widget<M, Theme, Renderer> for WideMenu<'_, M> {
    fn size(&self) -> Size<Length> {
        self.closed.as_widget().size()
    }

    fn tag(&self) -> tree::Tag {
        tree::Tag::stateless()
    }

    fn children(&self) -> Vec<Tree> {
        vec![Tree::new(&self.closed)]
    }

    fn diff(&self, tree: &mut Tree) {
        tree.diff_children(std::slice::from_ref(&self.closed));
    }

    fn layout(
        &mut self,
        tree: &mut Tree,
        renderer: &Renderer,
        limits: &layout::Limits,
    ) -> layout::Node {
        let node = self
            .closed
            .as_widget_mut()
            .layout(&mut tree.children[0], renderer, limits);
        let size = node.size();
        self.wide = layout::Node::new(Size::new(self.menu_width.max(size.width), size.height));
        node
    }

    fn operate(
        &mut self,
        tree: &mut Tree,
        layout: Layout<'_>,
        renderer: &Renderer,
        operation: &mut dyn Operation,
    ) {
        self.closed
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
        self.closed.as_widget_mut().update(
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

    fn mouse_interaction(
        &self,
        tree: &Tree,
        layout: Layout<'_>,
        cursor: mouse::Cursor,
        viewport: &Rectangle,
        renderer: &Renderer,
    ) -> mouse::Interaction {
        self.closed.as_widget().mouse_interaction(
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
        self.closed.as_widget().draw(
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
        let bounds = layout.bounds();
        // The list takes its width and place from the layout it is given.
        let at = Layout::with_offset(Vector::new(bounds.x, bounds.y), &self.wide);
        self.closed.as_widget_mut().overlay(
            &mut tree.children[0],
            at,
            renderer,
            viewport,
            translation,
        )
    }
}
