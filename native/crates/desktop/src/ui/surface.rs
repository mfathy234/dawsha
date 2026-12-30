//! A wrapper that draws its content unchanged while telling the styles under it where they are:
//! inside a card (a card there draws no surface of its own), or in the head of a table (the head
//! band follows the frame's round corners).

use super::tokens::R_CARD;
use iced::advanced::layout::{self, Layout};
use iced::advanced::widget::{tree, Operation, Tree, Widget};
use iced::advanced::{mouse, overlay, renderer, Clipboard, Shell};
use iced::{
    border::Radius, Background, Border, Color, Element, Event, Length, Rectangle, Renderer, Size,
    Theme, Vector,
};
use std::cell::Cell;

thread_local! {
    static CARDS: Cell<usize> = const { Cell::new(0) };
}

/// Whether the style being asked for now belongs to something drawn inside a card.
pub(crate) fn in_card() -> bool {
    CARDS.with(|depth| depth.get() > 0)
}

#[derive(Clone, Copy)]
enum Role {
    CardBody,
    HeadBand(Color),
    /// Boxes in the shape of another theme.
    Shaped(Option<iced_wgpu::shape::Shape>),
}

/// Marks `content` as the inside of a card.
pub(crate) fn card_body<'a, M: 'a>(content: impl Into<Element<'a, M>>) -> Element<'a, M> {
    Element::new(Surface {
        content: content.into(),
        role: Role::CardBody,
    })
}

/// Draws the boxes of `content` as the theme made of `stuff` does, whatever the window's own theme is.
pub(crate) fn shaped<'a, M: 'a>(
    stuff: Option<super::paper::Stuff>,
    content: impl Into<Element<'a, M>>,
) -> Element<'a, M> {
    Element::new(Surface {
        content: content.into(),
        role: Role::Shaped(super::paper::shape_of(stuff)),
    })
}

/// Fills `color` behind a table head cell, rounding the corners that meet the table's frame.
pub(crate) fn head_band<'a, M: 'a>(
    color: Color,
    content: impl Into<Element<'a, M>>,
) -> Element<'a, M> {
    Element::new(Surface {
        content: content.into(),
        role: Role::HeadBand(color),
    })
}

struct Surface<'a, M> {
    content: Element<'a, M>,
    role: Role,
}

/// The corners of a head cell at `bounds` that sit in the visible top corners of its table.
fn band_radius(bounds: Rectangle, table: Rectangle) -> Radius {
    let near = |a: f32, b: f32| (a - b).abs() < 1.5;
    let top = near(bounds.y, table.y);
    let corner = |at_edge: bool| if top && at_edge { R_CARD - 1.0 } else { 0.0 };
    Radius {
        top_left: corner(near(bounds.x, table.x)),
        top_right: corner(near(bounds.x + bounds.width, table.x + table.width)),
        bottom_right: 0.0,
        bottom_left: 0.0,
    }
}

impl<M> Widget<M, Theme, Renderer> for Surface<'_, M> {
    fn tag(&self) -> tree::Tag {
        self.content.as_widget().tag()
    }
    fn state(&self) -> tree::State {
        self.content.as_widget().state()
    }
    fn children(&self) -> Vec<Tree> {
        self.content.as_widget().children()
    }
    fn diff(&self, tree: &mut Tree) {
        self.content.as_widget().diff(tree);
    }
    fn size(&self) -> Size<Length> {
        self.content.as_widget().size()
    }
    fn size_hint(&self) -> Size<Length> {
        self.content.as_widget().size_hint()
    }
    fn layout(
        &mut self,
        tree: &mut Tree,
        renderer: &Renderer,
        limits: &layout::Limits,
    ) -> layout::Node {
        self.content.as_widget_mut().layout(tree, renderer, limits)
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
            .operate(tree, layout, renderer, operation);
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
        self.content.as_widget_mut().update(
            tree, event, layout, cursor, renderer, clipboard, shell, viewport,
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
        let mut window = None;
        match self.role {
            Role::Shaped(shape) => window = iced_wgpu::shape::replace(shape),
            Role::CardBody => CARDS.with(|depth| depth.set(depth.get() + 1)),
            Role::HeadBand(color) => renderer.fill_quad(
                renderer::Quad {
                    bounds: layout.bounds(),
                    border: Border {
                        radius: band_radius(layout.bounds(), *viewport),
                        ..Border::default()
                    },
                    ..renderer::Quad::default()
                },
                Background::Color(color),
            ),
        }
        self.content
            .as_widget()
            .draw(tree, renderer, theme, style, layout, cursor, viewport);
        match self.role {
            Role::CardBody => CARDS.with(|depth| depth.set(depth.get().saturating_sub(1))),
            Role::Shaped(_) => {
                iced_wgpu::shape::replace(window);
            }
            Role::HeadBand(_) => {}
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
        self.content
            .as_widget()
            .mouse_interaction(tree, layout, cursor, viewport, renderer)
    }
    fn overlay<'b>(
        &'b mut self,
        tree: &'b mut Tree,
        layout: Layout<'b>,
        renderer: &Renderer,
        viewport: &Rectangle,
        translation: Vector,
    ) -> Option<overlay::Element<'b, M, Theme, Renderer>> {
        self.content
            .as_widget_mut()
            .overlay(tree, layout, renderer, viewport, translation)
    }
}
