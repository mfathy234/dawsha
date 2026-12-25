//! Lets the floating Pip give way to Pip's card on Home: the card marks a flag while it is drawn in view, and
//! what stands over the window is left undrawn and deaf while the flag is set.

use iced::advanced::layout::{self, Layout};
use iced::advanced::widget::{Operation, Tree};
use iced::advanced::{mouse, overlay, renderer, Clipboard, Shell, Widget};
use iced::{Element, Event, Length, Rectangle, Renderer, Size, Theme, Vector};
use std::cell::Cell;
use std::rc::Rc;

/// How far down Pip's card its picture starts to show.
const PIP_SHOWS: f32 = 48.0;

#[derive(Clone)]
enum Role {
    /// Forgets the notice before the window is drawn again.
    NoNotice(Rc<Cell<f32>>),
    /// Notes how far up from the window's bottom the notice reaches.
    Notice(Rc<Cell<f32>>),
    Clear,
    Mark {
        whole: bool,
    },
    GiveWay,
    Take,
}

/// Clears the flag before the page that may set it again is drawn.
pub fn seat_clear<'a, M: 'a>(
    seat: &Rc<Cell<bool>>,
    content: impl Into<Element<'a, M>>,
) -> Element<'a, M> {
    wrap(seat, Role::Clear, content.into())
}

/// Sets the flag while the picture on the card is in view, or the whole card when `whole`.
pub fn seat_mark<'a, M: 'a>(
    seat: &Rc<Cell<bool>>,
    whole: bool,
    content: impl Into<Element<'a, M>>,
) -> Element<'a, M> {
    wrap(seat, Role::Mark { whole }, content.into())
}

/// Draws `content` and passes it events only while the flag is clear.
pub fn seat_give_way<'a, M: 'a>(
    seat: &Rc<Cell<bool>>,
    content: impl Into<Element<'a, M>>,
) -> Element<'a, M> {
    wrap(seat, Role::GiveWay, content.into())
}

/// Draws `content`, which stands after the mark that sets the flag, only while the flag is set.
pub fn seat_take<'a, M: 'a>(
    seat: &Rc<Cell<bool>>,
    content: impl Into<Element<'a, M>>,
) -> Element<'a, M> {
    wrap(seat, Role::Take, content.into())
}

/// The whole window: forgets the last notice in its corner before drawing.
pub fn notice_clear<'a, M: 'a>(
    reach: &Rc<Cell<f32>>,
    content: impl Into<Element<'a, M>>,
) -> Element<'a, M> {
    let role = Role::NoNotice(Rc::clone(reach));
    wrap(&Rc::default(), role, content.into())
}

/// A notice in the window's bottom corner, whose height the floating Pip keeps clear of.
pub fn notice_mark<'a, M: 'a>(
    reach: &Rc<Cell<f32>>,
    content: impl Into<Element<'a, M>>,
) -> Element<'a, M> {
    let role = Role::Notice(Rc::clone(reach));
    wrap(&Rc::default(), role, content.into())
}

/// How far up from the bottom of `window` the card inside a layer over the whole window reaches.
fn reach_of(layer: Layout<'_>, window: Rectangle) -> f32 {
    let mut at = layer;
    // The layers around the card are as wide as the room the notice has; one may end above the page's own bottom bar.
    let full = layer.bounds().width;
    while at.bounds().width >= full - 1.0 {
        let Some(inner) = at.children().next() else {
            return 0.0;
        };
        at = inner;
    }
    (window.y + window.height - at.bounds().y).max(0.0)
}

fn wrap<'a, M: 'a>(seat: &Rc<Cell<bool>>, role: Role, content: Element<'a, M>) -> Element<'a, M> {
    Element::new(Seat {
        content,
        seat: Rc::clone(seat),
        role,
    })
}

struct Seat<'a, M> {
    content: Element<'a, M>,
    seat: Rc<Cell<bool>>,
    role: Role,
}

impl<M> Seat<'_, M> {
    fn gone(&self) -> bool {
        match self.role {
            Role::GiveWay => self.seat.get(),
            Role::Take => !self.seat.get(),
            Role::Clear | Role::Mark { .. } | Role::NoNotice(_) | Role::Notice(_) => false,
        }
    }
}

impl<'a, M: 'a> Widget<M, Theme, Renderer> for Seat<'a, M> {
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
        if self.gone() {
            return;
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
        match &self.role {
            Role::NoNotice(reach) => reach.set(0.0),
            Role::Notice(reach) => reach.set(reach.get().max(reach_of(layout, layout.bounds()))),
            Role::Clear => self.seat.set(false),
            Role::Mark { whole } => {
                let bounds = layout.bounds();
                let need = if *whole {
                    bounds.height - 0.5
                } else {
                    PIP_SHOWS.min(bounds.height)
                };
                if viewport
                    .intersection(&bounds)
                    .is_some_and(|seen| seen.height >= need)
                {
                    self.seat.set(true);
                }
            }
            Role::GiveWay | Role::Take if self.gone() => return,
            Role::GiveWay | Role::Take => {}
        }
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
    fn mouse_interaction(
        &self,
        tree: &Tree,
        layout: Layout<'_>,
        cursor: mouse::Cursor,
        viewport: &Rectangle,
        renderer: &Renderer,
    ) -> mouse::Interaction {
        if self.gone() {
            return mouse::Interaction::None;
        }
        self.content.as_widget().mouse_interaction(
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
        if self.gone() {
            return None;
        }
        self.content.as_widget_mut().overlay(
            &mut tree.children[0],
            layout,
            renderer,
            viewport,
            translation,
        )
    }
}
