//! Small coloured marks: highlight rows, colour squares and the colour an agent has in charts.

use super::Look;
use crate::pane::Kind;
use crate::settings::Theme;
use crate::theme::mark;
use dawsha_usage::agent::Agent;
use iced::advanced::layout::{self, Layout};
use iced::advanced::widget::tree::{self, Tree};
use iced::advanced::widget::{Operation, Widget};
use iced::advanced::{mouse, renderer, Clipboard, Renderer as _, Shell};
use iced::{Color, Element, Event, Length, Rectangle, Renderer, Size};

/// A row with its highlight: a wash behind it and a bar in the `gutter` to its left, moving no character and
/// covering none. The bar and the wash reach that far outside the row, so the row's parent keeps the room.
pub fn highlighted<'a, M: 'a>(
    row: Element<'a, M>,
    color: Option<Color>,
    light: bool,
    height: Length,
    gutter: f32,
) -> Element<'a, M> {
    let Some(tint) = color else {
        return row;
    };
    Element::new(Highlighted {
        row,
        height,
        gutter,
        wash: tint.scale_alpha(if light { 0.2 } else { 0.14 }),
        bar: tint,
    })
}

const BAR_WIDTH: f32 = 3.0;

/// Where the bar of a highlighted row starting at `row` stands: in the gutter, against its outer edge.
fn bar_bounds(row: Rectangle, gutter: f32) -> Rectangle {
    Rectangle {
        x: row.x - gutter + 1.0,
        width: BAR_WIDTH,
        ..row
    }
}

struct Highlighted<'a, M> {
    row: Element<'a, M>,
    height: Length,
    gutter: f32,
    wash: Color,
    bar: Color,
}

impl<M> Widget<M, iced::Theme, Renderer> for Highlighted<'_, M> {
    fn tag(&self) -> tree::Tag {
        self.row.as_widget().tag()
    }

    fn state(&self) -> tree::State {
        self.row.as_widget().state()
    }

    fn children(&self) -> Vec<Tree> {
        self.row.as_widget().children()
    }

    fn diff(&self, tree: &mut Tree) {
        self.row.as_widget().diff(tree);
    }

    fn size(&self) -> Size<Length> {
        Size::new(Length::Fill, self.height)
    }

    fn layout(
        &mut self,
        tree: &mut Tree,
        renderer: &Renderer,
        limits: &layout::Limits,
    ) -> layout::Node {
        let limits = limits.width(Length::Fill).height(self.height);
        let child = self.row.as_widget_mut().layout(tree, renderer, &limits);
        let size = limits.resolve(Length::Fill, self.height, child.size());
        layout::Node::with_children(size, vec![child])
    }

    fn operate(
        &mut self,
        tree: &mut Tree,
        layout: Layout<'_>,
        renderer: &Renderer,
        operation: &mut dyn Operation,
    ) {
        if let Some(child) = layout.children().next() {
            self.row
                .as_widget_mut()
                .operate(tree, child, renderer, operation);
        }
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
        if let Some(child) = layout.children().next() {
            self.row.as_widget_mut().update(
                tree, event, child, cursor, renderer, clipboard, shell, viewport,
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
        layout
            .children()
            .next()
            .map_or_else(mouse::Interaction::default, |child| {
                self.row
                    .as_widget()
                    .mouse_interaction(tree, child, cursor, viewport, renderer)
            })
    }

    fn draw(
        &self,
        tree: &Tree,
        renderer: &mut Renderer,
        theme: &iced::Theme,
        style: &renderer::Style,
        layout: Layout<'_>,
        cursor: mouse::Cursor,
        viewport: &Rectangle,
    ) {
        let bounds = layout.bounds();
        let wash = Rectangle {
            x: bounds.x - self.gutter,
            width: bounds.width + self.gutter,
            ..bounds
        };
        for (area, color) in [
            (wash, self.wash),
            (bar_bounds(bounds, self.gutter), self.bar),
        ] {
            renderer.fill_quad(
                renderer::Quad {
                    bounds: area,
                    ..renderer::Quad::default()
                },
                color,
            );
        }
        if let Some(child) = layout.children().next() {
            self.row
                .as_widget()
                .draw(tree, renderer, theme, style, child, cursor, viewport);
        }
    }
}

/// The colour an agent has in the usage chart.
pub fn agent_color(look: &Look, theme: Theme, agent: Agent) -> Color {
    match agent {
        Agent::Claude => mark(Kind::Claude, theme).1,
        Agent::Codex => look.p.text2,
        Agent::Agy => mark(Kind::Antigravity, theme).1,
    }
}
